//! What Windows knows about the desk: the song playing, the battery and the audio output.

use windows::Devices::Enumeration::DeviceInformation;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Media::Devices::{AudioDeviceRole, MediaDevice};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

use super::{Media, Power};

fn session() -> Option<Session> {
    Manager::RequestAsync()
        .ok()?
        .get()
        .ok()?
        .GetCurrentSession()
        .ok()
}

/// The song in the current media session, playing or paused.
pub fn now_playing() -> Option<Media> {
    let session = session()?;
    let properties = session.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let status = session.GetPlaybackInfo().ok()?.PlaybackStatus().ok()?;
    if status != Status::Playing && status != Status::Paused {
        return None;
    }
    let seconds = |ticks: i64| (ticks as f64 / 10_000_000.0).max(0.0);
    let (position, duration) = session.GetTimelineProperties().map_or((0.0, 0.0), |line| {
        let position = line.Position().map_or(0.0, |span| seconds(span.Duration));
        // `Position` is where the song was at `LastUpdatedTime`, not when it is read: apps
        // like Spotify only refresh their timeline now and then. Count the reading on to now
        // while the song plays, or lyrics drift off the music by the age of the snapshot.
        let age = line.LastUpdatedTime().map_or(0.0, |stamp| {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default();
            // A Windows FILETIME counts 100 ns ticks since 1601; Unix time starts in 1970.
            let ticks = 116_444_736_000_000_000
                + now.as_secs() as i64 * 10_000_000
                + i64::from(now.subsec_nanos() / 100);
            seconds(ticks - stamp.UniversalTime)
        });
        let playing = status == Status::Playing;
        let end = line.EndTime().map_or(0.0, |span| seconds(span.Duration));
        let position = if playing {
            let counted = position + age;
            if end > 0.0 { counted.min(end) } else { counted }
        } else {
            position
        };
        (position, end)
    });
    let words = |value: windows::core::Result<windows::core::HSTRING>| {
        value.map(|value| value.to_string()).unwrap_or_default()
    };
    Some(Media {
        title: words(properties.Title()),
        artist: words(properties.Artist()),
        album: words(properties.AlbumTitle()),
        playing: status == Status::Playing,
        position,
        duration,
    })
}

pub fn control(action: &str) {
    let Some(session) = session() else {
        return;
    };
    let asked = match action {
        "toggle" => session.TryTogglePlayPauseAsync(),
        "next" => session.TrySkipNextAsync(),
        "previous" => session.TrySkipPreviousAsync(),
        _ => return,
    };
    if let Ok(asked) = asked {
        let _ = asked.get();
    }
}

fn audio_output() -> Option<String> {
    let id = MediaDevice::GetDefaultAudioRenderId(AudioDeviceRole::Default).ok()?;
    if id.is_empty() {
        return None;
    }
    // The id is not for people; an output whose name can't be read is still an output.
    let name = DeviceInformation::CreateFromIdAsync(&id)
        .and_then(|asked| asked.get())
        .and_then(|device| device.Name())
        .map(|name| name.to_string())
        .unwrap_or_default();
    Some(name)
}

pub fn power() -> Power {
    let mut raw = SYSTEM_POWER_STATUS::default();
    // SAFETY: `raw` is a SYSTEM_POWER_STATUS for the call to fill.
    let read = unsafe { GetSystemPowerStatus(&mut raw) }.is_ok();
    Power {
        battery: (read && raw.BatteryLifePercent != 255).then_some(raw.BatteryLifePercent),
        charging: read && raw.BatteryFlag & 0x08 != 0 && raw.BatteryFlag & 0x80 == 0,
        plugged: read && raw.ACLineStatus == 1,
        audio: audio_output(),
    }
}
