//! One short-lived readout shared by the Notch on every monitor.
use std::time::{Duration, Instant};

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Volume,
    Brightness,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    pub kind: Kind,
    pub muted: bool,
    pub value: u8,
    from: u8,
    at: Instant,
}

impl Level {
    pub const HOLD: Duration = Duration::from_millis(1450);
    pub const SLIDE: Duration = Duration::from_millis(145);

    pub fn remaining(self) -> Option<Duration> {
        Self::HOLD.checked_sub(self.at.elapsed())
    }

    pub fn fraction(self, motion: bool) -> f32 {
        let end = if self.muted {
            0.0
        } else {
            f32::from(self.value)
        };
        if !motion {
            return end / 100.0;
        }
        let t = (self.at.elapsed().as_secs_f32() / Self::SLIDE.as_secs_f32()).min(1.0);
        (end + (f32::from(self.from) - end) * (1.0 - t).powi(3)) / 100.0
    }

    pub fn sliding(self) -> bool {
        self.at.elapsed() < Self::SLIDE
    }
}

#[cfg(any(windows, test))]
fn change(kind: Kind, before: Option<(u8, bool)>, after: (u8, bool)) -> Option<Level> {
    let (previous, muted) = before?;
    if (previous, muted) == after {
        return None;
    }
    Some(Level {
        kind,
        from: if muted { 0 } else { previous },
        value: after.0,
        muted: after.1,
        at: Instant::now(),
    })
}

#[cfg(windows)]
pub fn start(wake: impl Fn() + Send + Sync + Clone + 'static) {
    let publish = move |level| {
        super::with(|shared| shared.desk.level = Some(level));
        wake();
    };
    let audio = publish.clone();
    std::thread::spawn(move || platform::audio(audio));
    std::thread::spawn(move || platform::brightness(publish));
}

#[cfg(windows)]
mod platform {
    use super::{Kind, Level, change};
    use std::{sync::mpsc, thread, time::Duration};
    use windows::{
        Win32::{
            Foundation::PROPERTYKEY,
            Media::Audio::{
                AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, EDataFlow, ERole,
                Endpoints::{
                    IAudioEndpointVolume, IAudioEndpointVolumeCallback,
                    IAudioEndpointVolumeCallback_Impl,
                },
                IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl,
                MMDeviceEnumerator, eMultimedia, eRender,
            },
            System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
        },
        core::{PCWSTR, Result, implement},
    };

    enum Event {
        Device,
        Volume(u8, bool),
    }

    // COM callbacks enqueue values only. Rebinding a device inside a callback can deadlock.
    #[implement(IAudioEndpointVolumeCallback, IMMNotificationClient)]
    struct Listener(mpsc::Sender<Event>);

    impl IAudioEndpointVolumeCallback_Impl for Listener_Impl {
        fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
            // Windows owns the payload for the duration of OnNotify.
            if let Some(data) = unsafe { data.as_ref() } {
                let _ = self.0.send(Event::Volume(
                    percent(data.fMasterVolume),
                    data.bMuted.as_bool(),
                ));
            }
            Ok(())
        }
    }

    impl IMMNotificationClient_Impl for Listener_Impl {
        fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
            if flow == eRender && role == eMultimedia {
                let _ = self.0.send(Event::Device);
            }
            Ok(())
        }
        fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
            Ok(())
        }
        fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
            Ok(())
        }
        fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
            Ok(())
        }
        fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
            Ok(())
        }
    }

    fn percent(value: f32) -> u8 {
        (value * 100.0).round().clamp(0., 100.) as u8
    }

    pub fn audio(publish: impl Fn(Level)) {
        // All Core Audio objects live on this one process-lifetime MTA thread.
        if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
            return;
        }
        loop {
            if listen(&publish).is_err() {
                thread::sleep(Duration::from_secs(3));
            }
        }
    }

    fn listen(publish: &impl Fn(Level)) -> Result<()> {
        use windows::core::Interface;
        let (tx, rx) = mpsc::channel();
        let callback: IAudioEndpointVolumeCallback = Listener(tx).into();
        let devices: IMMNotificationClient = callback.cast()?;
        // The callback objects stay alive through both unregistration calls.
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
            let endpoint: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            let mut last = (
                percent(endpoint.GetMasterVolumeLevelScalar()?),
                endpoint.GetMute()?.as_bool(),
            );
            enumerator.RegisterEndpointNotificationCallback(&devices)?;
            let registered = endpoint.RegisterControlChangeNotify(&callback);
            if registered.is_ok() {
                while let Ok(Event::Volume(value, muted)) = rx.recv() {
                    let next = (value, muted);
                    if let Some(level) = change(Kind::Volume, Some(last), next) {
                        publish(level);
                    }
                    last = next;
                }
                let _ = endpoint.UnregisterControlChangeNotify(&callback);
            }
            let _ = enumerator.UnregisterEndpointNotificationCallback(&devices);
            registered
        }
    }

    #[derive(serde::Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Screen {
        current_brightness: u8,
    }
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Reading {
        brightness: u8,
    }

    pub fn brightness(publish: impl Fn(Level)) {
        loop {
            let Ok(wmi) = wmi::WMIConnection::with_namespace_path("ROOT\\WMI") else {
                return;
            };
            let read = || {
                wmi.raw_query::<Screen>(
                    "SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active = TRUE",
                )
                .ok()?
                .first()
                .map(|screen| screen.current_brightness.min(100))
            };
            let mut last = read();
            let mut update = |value: u8, event: bool| {
                // The first event is a real adjustment even if the baseline query failed.
                if event && last.is_none() {
                    publish(Level {
                        kind: Kind::Brightness,
                        value,
                        from: value,
                        muted: false,
                        at: std::time::Instant::now(),
                    });
                }
                if let Some(level) =
                    change(Kind::Brightness, last.map(|v| (v, false)), (value, false))
                {
                    publish(level);
                }
                last = Some(value);
            };
            if let Ok(events) =
                wmi.raw_notification::<Reading>("SELECT * FROM WmiMonitorBrightnessEvent")
            {
                for event in events {
                    let Ok(event) = event else { break };
                    let value = event.brightness.min(100);
                    update(value, true);
                }
            } else {
                // Some drivers expose the current value without a change event.
                while let Some(value) = read() {
                    update(value, false);
                    thread::sleep(Duration::from_millis(250));
                }
                return;
            }
            thread::sleep(Duration::from_secs(5));
        }
    }
}

#[test]
fn changes_skip_initial_reading_and_expire_after_the_last_adjustment() {
    for kind in [Kind::Volume, Kind::Brightness] {
        assert!(change(kind, None, (45, false)).is_none());
        assert!(change(kind, Some((45, false)), (45, false)).is_none());
        for value in [20, 80] {
            let mut level = change(kind, Some((45, false)), (value, false)).unwrap();
            assert_eq!(level.fraction(false), f32::from(value) / 100.);
            assert!(level.remaining().is_some());
            level.at -= Level::HOLD + Duration::from_millis(1);
            assert!(level.remaining().is_none());
            assert_eq!(level.fraction(true), level.fraction(false));
        }
    }
    let muted = change(Kind::Volume, Some((60, false)), (60, true)).unwrap();
    assert_eq!(muted.fraction(false), 0.);
}
