use std::ffi::c_void;

#[repr(C)]
struct Credential {
    flags: u32,
    kind: u32,
    target: *mut u16,
    comment: *mut u16,
    last_written: [u32; 2],
    size: u32,
    blob: *mut u8,
    persist: u32,
    attribute_count: u32,
    attributes: *mut c_void,
    alias: *mut u16,
    user: *mut u16,
}

#[link(name = "advapi32")]
extern "system" {
    fn CredReadW(
        target: *const u16,
        kind: u32,
        flags: u32,
        credential: *mut *mut Credential,
    ) -> i32;
    fn CredWriteW(credential: *const Credential, flags: u32) -> i32;
    fn CredDeleteW(target: *const u16, kind: u32, flags: u32) -> i32;
    fn CredFree(buffer: *mut c_void);
}

pub fn delete() -> Result<(), String> {
    if unsafe { CredDeleteW(wide("gemini:antigravity").as_ptr(), 1, 0) } == 0 {
        let error = std::io::Error::last_os_error();
        if error.raw_os_error() != Some(1168) {
            return Err(error.to_string());
        }
    }
    Ok(())
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

pub fn read() -> Result<Option<Vec<u8>>, String> {
    let target = wide("gemini:antigravity");
    let mut pointer = std::ptr::null_mut();
    unsafe {
        if CredReadW(target.as_ptr(), 1, 0, &mut pointer) == 0 {
            let error = std::io::Error::last_os_error();
            return if error.raw_os_error() == Some(1168) {
                Ok(None)
            } else {
                Err(error.to_string())
            };
        }
        let credential = &*pointer;
        let bytes = std::slice::from_raw_parts(credential.blob, credential.size as usize).to_vec();
        CredFree(pointer.cast());
        Ok(Some(bytes))
    }
}

pub fn write(bytes: &[u8]) -> Result<(), String> {
    let mut target = wide("gemini:antigravity");
    let mut user = wide("antigravity");
    let credential = Credential {
        flags: 0,
        kind: 1,
        target: target.as_mut_ptr(),
        comment: std::ptr::null_mut(),
        last_written: [0; 2],
        size: bytes.len() as u32,
        blob: bytes.as_ptr() as *mut u8,
        persist: 2,
        attribute_count: 0,
        attributes: std::ptr::null_mut(),
        alias: std::ptr::null_mut(),
        user: user.as_mut_ptr(),
    };
    if unsafe { CredWriteW(&credential, 0) } == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(())
}
