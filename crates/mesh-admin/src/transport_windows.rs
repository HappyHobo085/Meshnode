use std::io;
use std::os::windows::io::AsRawHandle;
use std::time::Duration;

use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeServer, ServerOptions};
use tokio::time::Instant;
use tracing::warn;
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_PIPE_BUSY, HANDLE, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo,
    SDDL_REVISION_1, SE_KERNEL_OBJECT,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
    SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};

use crate::AdminError;
use crate::transport::{Access, AdminStream};

const BUSY_RETRY: Duration = Duration::from_millis(50);
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);
const LOCAL_SERVICE: &str = "S-1-5-19";
const LOCAL_SYSTEM: &str = "S-1-5-18";

pub(crate) struct Listener {
    name: String,
    sd: SecurityDescriptor,
    next: Option<NamedPipeServer>,
}

impl Listener {
    pub(crate) fn bind(name: &str, access: &Access) -> Result<Listener, AdminError> {
        let sddl = pipe_sddl(&current_user_sid()?, access)?;
        let sd = SecurityDescriptor::from_sddl(&sddl)?;
        let first = create(name, &sd, true).map_err(|e| {
            if e.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) {
                AdminError::InUse(name.to_string())
            } else {
                AdminError::Io(e)
            }
        })?;
        Ok(Listener {
            name: name.to_string(),
            sd,
            next: Some(first),
        })
    }

    pub(crate) async fn accept(&mut self) -> io::Result<AdminStream> {
        let server = match self.next.take() {
            Some(s) => s,
            None => create(&self.name, &self.sd, false)?,
        };
        let connected = server.connect().await;
        match create(&self.name, &self.sd, false) {
            Ok(next) => self.next = Some(next),
            Err(e) => warn!(pipe = %self.name, "creating the next admin pipe instance: {e}"),
        }
        connected?;
        Ok(Box::new(server))
    }
}

fn create(name: &str, sd: &SecurityDescriptor, first: bool) -> io::Result<NamedPipeServer> {
    let mut attrs = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd.0,
        bInheritHandle: 0,
    };
    let mut opts = ServerOptions::new();
    opts.first_pipe_instance(first).reject_remote_clients(true);
    unsafe {
        opts.create_with_security_attributes_raw(
            name,
            (&mut attrs as *mut SECURITY_ATTRIBUTES).cast(),
        )
    }
}

pub(crate) async fn connect(name: &str) -> Result<AdminStream, AdminError> {
    let deadline = Instant::now() + BUSY_TIMEOUT;
    loop {
        match ClientOptions::new().open(name) {
            Ok(c) => {
                let account = server_account(c.as_raw_handle())?;
                if !trusted_server(&account, &current_user_sid()?) {
                    return Err(AdminError::Untrusted {
                        endpoint: name.to_string(),
                        account,
                    });
                }
                return Ok(Box::new(c));
            }
            Err(e) if e.raw_os_error() == Some(ERROR_FILE_NOT_FOUND as i32) => {
                return Err(AdminError::NotRunning);
            }
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) => {
                if Instant::now() >= deadline {
                    return Err(AdminError::Busy);
                }
                tokio::time::sleep(BUSY_RETRY).await;
            }
            Err(e) => return Err(AdminError::Io(e)),
        }
    }
}

fn trusted_server(account: &str, current: &str) -> bool {
    account == LOCAL_SERVICE || account == LOCAL_SYSTEM || account == current
}

fn server_account(pipe: HANDLE) -> io::Result<String> {
    match server_process_sid(pipe) {
        Err(e) if e.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) => pipe_owner_sid(pipe),
        r => r,
    }
}

fn server_process_sid(pipe: HANDLE) -> io::Result<String> {
    let mut pid = 0u32;
    if unsafe { GetNamedPipeServerProcessId(pipe, &mut pid) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return Err(io::Error::last_os_error());
    }
    let sid = token_user_sid(process);
    unsafe { CloseHandle(process) };
    sid
}

fn pipe_owner_sid(pipe: HANDLE) -> io::Result<String> {
    let mut owner: PSID = std::ptr::null_mut();
    let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    let r = unsafe {
        GetSecurityInfo(
            pipe,
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut owner,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut sd,
        )
    };
    if r != 0 {
        return Err(io::Error::from_raw_os_error(r as i32));
    }
    let sid = sid_string(owner);
    unsafe { LocalFree(sd) };
    sid
}

fn pipe_sddl(own_sid: &str, access: &Access) -> Result<String, AdminError> {
    let mut sddl = format!("O:{own_sid}D:P(A;;GA;;;{own_sid})(A;;GA;;;BA)");
    match access {
        Access::CurrentUserOnly => {}
        Access::WindowsUser { sid } => {
            if !valid_account_sid(sid) {
                return Err(AdminError::InvalidAccess(format!(
                    "{sid:?} is not a user account SID"
                )));
            }
            sddl.push_str(&format!("(A;;GA;;;{sid})"));
        }
    }
    Ok(sddl)
}

fn valid_sid(s: &str) -> bool {
    s.strip_prefix("S-1-").is_some_and(|rest| {
        rest.split('-')
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    })
}

fn valid_account_sid(s: &str) -> bool {
    valid_sid(s) && (s.starts_with("S-1-5-21-") || s.starts_with("S-1-12-1-")) && s.len() > 9
}

struct SecurityDescriptor(PSECURITY_DESCRIPTOR);

unsafe impl Send for SecurityDescriptor {}
unsafe impl Sync for SecurityDescriptor {}

impl SecurityDescriptor {
    fn from_sddl(sddl: &str) -> io::Result<SecurityDescriptor> {
        let w = wide(sddl);
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                w.as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(SecurityDescriptor(sd))
    }
}

impl Drop for SecurityDescriptor {
    fn drop(&mut self) {
        unsafe { LocalFree(self.0) };
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn take_local_wide(p: *mut u16) -> String {
    let mut len = 0;
    while unsafe { *p.add(len) } != 0 {
        len += 1;
    }
    let s = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, len) });
    unsafe { LocalFree(p.cast()) };
    s
}

fn current_user_sid() -> io::Result<String> {
    token_user_sid(unsafe { GetCurrentProcess() })
}

fn token_user_sid(process: HANDLE) -> io::Result<String> {
    let mut token: HANDLE = std::ptr::null_mut();
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut len = 0u32;
    unsafe { GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut len) };
    let mut buf = vec![0u64; (len as usize).div_ceil(8).max(1)];
    let ok =
        unsafe { GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), len, &mut len) };
    let err = io::Error::last_os_error();
    unsafe { CloseHandle(token) };
    if ok == 0 {
        return Err(err);
    }
    sid_string(unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid })
}

fn sid_string(sid: PSID) -> io::Result<String> {
    let mut text: *mut u16 = std::ptr::null_mut();
    if unsafe { ConvertSidToStringSidW(sid, &mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { take_local_wide(text) })
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::Security::Authorization::ConvertSecurityDescriptorToStringSecurityDescriptorW;
    use windows_sys::Win32::Security::DACL_SECURITY_INFORMATION;

    use super::*;

    fn dacl_of(client: &tokio::net::windows::named_pipe::NamedPipeClient) -> String {
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        let r = unsafe {
            GetSecurityInfo(
                client.as_raw_handle(),
                SE_KERNEL_OBJECT,
                DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut sd,
            )
        };
        assert_eq!(r, ERROR_SUCCESS);
        let mut text: *mut u16 = std::ptr::null_mut();
        let ok = unsafe {
            ConvertSecurityDescriptorToStringSecurityDescriptorW(
                sd,
                SDDL_REVISION_1,
                DACL_SECURITY_INFORMATION,
                &mut text,
                std::ptr::null_mut(),
            )
        };
        assert_ne!(ok, 0);
        unsafe { LocalFree(sd) };
        unsafe { take_local_wide(text) }
    }

    fn sddl_token(sid: &str) -> &str {
        if sid.starts_with("S-1-5-21-") && sid.ends_with("-500") {
            "LA"
        } else if sid.starts_with("S-1-5-21-") && sid.ends_with("-501") {
            "LG"
        } else {
            sid
        }
    }

    fn pipe_name(tag: &str) -> String {
        format!(r"\\.\pipe\meshnode-admin-test-{tag}-{}", std::process::id())
    }

    #[tokio::test]
    async fn pipe_dacl_grants_daemon_admins_and_recorded_user_only() {
        let own = current_user_sid().unwrap();
        assert!(valid_sid(&own), "{own}");
        let name = pipe_name("dacl");
        let mut l = Listener::bind(
            &name,
            &Access::WindowsUser {
                sid: "S-1-5-21-1-2-3-1001".into(),
            },
        )
        .unwrap();
        let client = ClientOptions::new().open(&name).unwrap();
        let dacl = dacl_of(&client);
        assert!(dacl.starts_with("D:P"), "{dacl}");
        assert!(
            dacl.contains(&format!(";;;{})", sddl_token(&own))),
            "{dacl}"
        );
        assert!(dacl.contains(";;;BA)"), "{dacl}");
        assert!(dacl.contains(";;;S-1-5-21-1-2-3-1001)"), "{dacl}");
        assert_eq!(dacl.matches("(A;").count(), 3, "{dacl}");
        assert!(
            !dacl.contains(";;;WD)") && !dacl.contains(";;;AN)"),
            "{dacl}"
        );
        let _served = l.accept().await.unwrap();
        let second = ClientOptions::new().open(&name).unwrap();
        assert_eq!(dacl_of(&second), dacl);
        drop(client);

        let name = pipe_name("own");
        let _l = Listener::bind(&name, &Access::CurrentUserOnly).unwrap();
        let dacl = dacl_of(&ClientOptions::new().open(&name).unwrap());
        assert_eq!(dacl.matches("(A;").count(), 2, "{dacl}");
    }

    #[tokio::test]
    async fn client_trusts_a_pipe_served_by_its_own_user() {
        let own = current_user_sid().unwrap();
        let name = pipe_name("trust");
        let mut l = Listener::bind(&name, &Access::CurrentUserOnly).unwrap();
        let client = ClientOptions::new().open(&name).unwrap();
        let _served = l.accept().await.unwrap();
        let pipe = client.as_raw_handle();
        assert_eq!(server_process_sid(pipe).unwrap(), own);
        assert_eq!(
            pipe_owner_sid(pipe).unwrap(),
            own,
            "the daemon owns its pipe"
        );
        assert_eq!(server_account(pipe).unwrap(), own);
        drop(client);
        assert!(connect(&name).await.is_ok());
    }

    #[test]
    fn only_service_accounts_or_the_current_user_are_trusted() {
        let me = "S-1-5-21-1-2-3-1001";
        assert!(trusted_server(me, me));
        assert!(trusted_server(LOCAL_SERVICE, me));
        assert!(trusted_server(LOCAL_SYSTEM, me));
        for other in ["S-1-5-21-1-2-3-1002", "S-1-5-20", "S-1-5-32-544", "S-1-1-0"] {
            assert!(!trusted_server(other, me), "{other}");
        }
        let e = AdminError::Untrusted {
            endpoint: "pipe".into(),
            account: "S-1-5-21-9".into(),
        };
        assert!(e.to_string().contains("S-1-5-21-9"), "{e}");
    }

    #[test]
    fn sid_strings_are_checked() {
        assert!(valid_sid("S-1-5-21-1-2-3-1001"));
        assert!(valid_sid("S-1-5-19"));
        for bad in [
            "",
            "S-1-",
            "S-1-5-",
            "S-1-5-x",
            "BA",
            "S-1-5)(A;;GA;;;WD",
            "s-1-5-19",
        ] {
            assert!(!valid_sid(bad), "{bad}");
        }
        assert!(matches!(
            pipe_sddl(
                "S-1-5-19",
                &Access::WindowsUser {
                    sid: "S-1-5)(A;;GA;;;WD".into()
                }
            ),
            Err(AdminError::InvalidAccess(_))
        ));
    }

    #[test]
    fn only_account_sids_reach_the_pipe() {
        assert!(valid_account_sid("S-1-5-21-1-2-3-1001"));
        assert!(valid_account_sid("S-1-12-1-1-2-3-4"));
        for group in [
            "S-1-1-0",
            "S-1-5-11",
            "S-1-5-32-545",
            "S-1-5-21-",
            "S-1-5-21",
        ] {
            assert!(!valid_account_sid(group), "{group}");
            assert!(matches!(
                pipe_sddl("S-1-5-19", &Access::WindowsUser { sid: group.into() }),
                Err(AdminError::InvalidAccess(_))
            ));
        }
    }
}
