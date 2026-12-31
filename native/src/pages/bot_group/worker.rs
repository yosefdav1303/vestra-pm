//! A bounded model-only child process. Production Stop terminates the actual
//! child (and its HTTP socket), not merely a chat callback. The provider may
//! already have processed/billed the request; no external cancellation claim.
use super::super::ai;
use serde::{Deserialize,Serialize};
use std::io::{Read,Write};
use std::sync::mpsc::{Receiver,TryRecvError,channel};

const INPUT:u64=96_000;
const OUTPUT:u64=1_000_000;
const REPLY:usize=128_000;

#[derive(Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    name:String,kind:String,base:String,model:String,key:Option<String>,
    context_size:Option<u64>,system:String,prompt:String,
}
#[derive(Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Reply{pub answer:Option<String>,pub tokens:Option<u64>}
impl Wire{
    fn route(&self)->ai::Route{
        ai::Route{name:self.name.clone(),kind:self.kind.clone(),base:self.base.clone(),model:self.model.clone(),key:self.key.clone(),context_size:self.context_size}
    }
    fn valid(&self)->bool{
        let url=url::Url::parse(&self.base).ok();
        !self.model.trim().is_empty()&&self.model.len()<=512&&self.name.len()<=512&&self.kind.len()<=64
          &&self.key.as_ref().is_none_or(|key|key.len()<=8192)
          &&self.base.len()<=4096&&url.is_some_and(|u|matches!(u.scheme(),"http"|"https")&&u.host_str().is_some()&&u.username().is_empty()&&u.password().is_none())
          &&self.system.len()<=48_000&&self.prompt.len()<=12_000&&!self.prompt.trim().is_empty()
    }
}
fn perform(wire:&Wire)->Reply{
    if !wire.valid(){return Reply{answer:None,tokens:None}}
    match ai::group_send_detail(&wire.route(),&wire.system,&wire.prompt){
        Ok((text,usage)) if !text.trim().is_empty()&&text.len()<=REPLY&&!crate::acp::errors::posing(&text)=>Reply{answer:Some(text),tokens:usage.total},
        _=>Reply{answer:None,tokens:None},
    }
}

/// Only the explicit internal worker flag reaches this function. It has no
/// workspace, keyring, tools, chat, file reads or shell access. Credentials
/// are passed once on inherited stdin, never in argv, file or logs.
pub(crate) fn run(){
    let mut bytes=Vec::new();
    let reply=if std::io::stdin().take(INPUT+1).read_to_end(&mut bytes).is_ok()&&bytes.len() as u64<=INPUT {
        serde_json::from_slice::<Wire>(&bytes).ok().map(|wire|perform(&wire)).unwrap_or(Reply{answer:None,tokens:None})
    }else{Reply{answer:None,tokens:None}};
    bytes.fill(0);
    if let Ok(encoded)=serde_json::to_vec(&reply){let _=std::io::stdout().write_all(&encoded);}
}

#[cfg(all(windows,not(test)))]
struct JobGuard(isize);
#[cfg(all(windows,not(test)))]
impl JobGuard{
    fn bind(child:&std::process::Child)->Result<Self,String>{
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::JobObjects::{CreateJobObjectW,AssignProcessToJobObject,JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,JOBOBJECT_EXTENDED_LIMIT_INFORMATION,JobObjectExtendedLimitInformation,SetInformationJobObject};
        unsafe{
            let handle=CreateJobObjectW(None,None).map_err(|_|"Group process cleanup unavailable.".to_owned())?;
            let guard=Self(handle.0 as isize);
            let mut limits=JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags=JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(handle,JobObjectExtendedLimitInformation,std::ptr::from_ref(&limits).cast(),std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32).map_err(|_|"Group process cleanup unavailable.".to_owned())?;
            AssignProcessToJobObject(handle,HANDLE(child.as_raw_handle().cast())).map_err(|_|"Group process cleanup unavailable.".to_owned())?;
            Ok(guard)
        }
    }
}
#[cfg(all(windows,not(test)))]
impl Drop for JobGuard{fn drop(&mut self){unsafe{let _=windows::Win32::Foundation::CloseHandle(windows::Win32::Foundation::HANDLE(self.0 as *mut _));}}}

pub(super) struct Worker{
    pub id:u64,
    inbox:Receiver<Reply>,
    #[cfg(not(test))]
    child:std::process::Child,
    #[cfg(all(windows,not(test)))]
    _job:Option<JobGuard>,
}
impl Worker{
    pub fn spawn(id:u64,route:ai::Route,system:String,prompt:String)->Result<Self,String>{
        let wire=Wire{name:route.name,kind:route.kind,base:route.base,model:route.model,key:route.key,context_size:route.context_size,system,prompt};
        if !wire.valid(){return Err("Group model input exceeds its bounded scope.".into())}
        let (send,inbox)=channel();
        #[cfg(test)]
        {
            // Native logic tests use the same provider path and fake loopback.
            // The installed-app UAT exercises actual child termination.
            std::thread::Builder::new().name("group-test-provider".into()).spawn(move||{
                let _=send.send(perform(&wire));
            }).map_err(|_|"Group worker unavailable.".to_owned())?;
            Ok(Self{id,inbox})
        }
        #[cfg(not(test))]
        {
            use std::process::{Command,Stdio};
            let mut encoded=serde_json::to_vec(&wire).map_err(|_|"Group worker unavailable.".to_owned())?;
            if encoded.len() as u64>INPUT{return Err("Group model input exceeds its bounded scope.".into())}
            let exe=std::env::current_exe().map_err(|_|"Group worker unavailable.".to_owned())?;
            let mut command=Command::new(exe);
            command.arg("--vestra-group-worker").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
            #[cfg(windows)]{
                use std::os::windows::process::CommandExt;
                command.creation_flags(0x08000000); // CREATE_NO_WINDOW
            }
            #[cfg(target_os="linux")]
            {
                use std::os::unix::process::CommandExt;
                let parent=unsafe{libc::getpid()};
                // The worker cannot outlive a killed Main on Linux either.
                unsafe{command.pre_exec(move||{
                    if libc::prctl(libc::PR_SET_PDEATHSIG,libc::SIGKILL)!=0{return Err(std::io::Error::last_os_error())}
                    if libc::getppid()!=parent{libc::_exit(1)}
                    Ok(())
                });}
            }
            let mut child=command.spawn().map_err(|_|"Group worker unavailable.".to_owned())?;
            // Child blocks on stdin until the kill-on-close job is attached.
            // A failed binding never grants the model call.
            #[cfg(windows)]
            let job=match JobGuard::bind(&child){Ok(job)=>job,Err(e)=>{let _=child.kill();let _=child.wait();return Err(e)}};
            let (Some(mut input),Some(output))=(child.stdin.take(),child.stdout.take())else{
                let _=child.kill();let _=child.wait();return Err("Group worker unavailable.".into())
            };
            let launched=std::thread::Builder::new().name("group-child-pipes".into()).spawn(move||{
                let wrote=input.write_all(&encoded).is_ok();encoded.fill(0);drop(input);
                let mut bytes=Vec::new();
                let reply=if wrote&&output.take(OUTPUT+1).read_to_end(&mut bytes).is_ok()&&bytes.len() as u64<=OUTPUT{
                    serde_json::from_slice::<Reply>(&bytes).ok().unwrap_or(Reply{answer:None,tokens:None})
                }else{Reply{answer:None,tokens:None}};
                let _=send.send(reply);
                super::super::focus::wake_windows();
            });
            if launched.is_err(){let _=child.kill();let _=child.wait();return Err("Group worker unavailable.".into())}
            Ok(Self{id,inbox,child,#[cfg(windows)] _job:Some(job)})
        }
    }
    pub fn poll(&self)->Option<Reply>{
        match self.inbox.try_recv(){Ok(reply)=>Some(reply),Err(TryRecvError::Empty)=>None,Err(TryRecvError::Disconnected)=>Some(Reply{answer:None,tokens:None})}
    }
}
impl Drop for Worker{
    fn drop(&mut self){
        #[cfg(not(test))]{
            // Windows Job close also kills the process even if the direct kill
            // raced with a normal exit. No late response may land.
            #[cfg(windows)] {let _=self._job.take();}
            if self.child.try_wait().ok().flatten().is_none(){let _=self.child.kill();}
            let _=self.child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::time::Duration;
    #[test]
    fn group_route_refuses_redirect_to_another_endpoint(){
        let first=TcpListener::bind("127.0.0.1:0").unwrap();
        let redirected=TcpListener::bind("127.0.0.1:0").unwrap();
        redirected.set_nonblocking(true).unwrap();
        let target=format!("http://{}/other",redirected.local_addr().unwrap());
        let base=format!("http://{}",first.local_addr().unwrap());
        let responder=std::thread::spawn(move||{
            let(mut socket,_)=first.accept().unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let mut bytes=[0u8;8192];let _=socket.read(&mut bytes);
            let response=format!("HTTP/1.1 302 Found\r\nLocation: {target}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            socket.write_all(response.as_bytes()).unwrap();
        });
        let wire=Wire{name:"test".into(),kind:"ollama".into(),base,model:"fake".into(),key:None,context_size:None,system:"Only current user request".into(),prompt:"Synthetic".into()};
        let reply=perform(&wire);
        responder.join().unwrap();
        assert!(reply.answer.is_none());
        assert!(redirected.accept().is_err());
    }
}
