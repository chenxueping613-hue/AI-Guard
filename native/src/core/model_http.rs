//! Reuse the existing WinHTTP bindings, without sharing any cache, cookies or auth.
use super::*;
use std::time::Instant;
pub(crate) fn exchange(
    host: &str,
    port: u16,
    tls: bool,
    path: &str,
    headers: &str,
    body: Option<&[u8]>,
    mut receive: impl FnMut(&[u8], f64) -> Result<()>,
) -> Result<f64> {
    let start = Instant::now();
    let millis = || start.elapsed().as_secs_f64() * 1000.;
    let loopback = host == "127.0.0.1";
    if (!tls && !loopback) || headers.contains('\0') {
        return Err("不支持的传输设置".into());
    }
    unsafe {
        let session = handle(WinHttpOpen(
            wide("AI Guard Core / Model Check").as_ptr(),
            if loopback { 1 } else { 0 },
            null(),
            null(),
            0,
        ))?;
        ok(WinHttpSetTimeouts(
            session.0,
            5000,
            if body.is_none() { 1000 } else { 10000 },
            15000,
            if body.is_none() { 2000 } else { 60000 },
        ))?;
        let site = handle(WinHttpConnect(session.0, wide(host).as_ptr(), port, 0))?;
        let request = handle(WinHttpOpenRequest(
            site.0,
            wide(if body.is_some() { "POST" } else { "GET" }).as_ptr(),
            wide(path).as_ptr(),
            null(),
            null(),
            null(),
            if tls { 0x00800000 } else { 0 },
        ))?;
        ok(WinHttpSetOption(request.0, 63, &7, 4))?;
        let payload = body.unwrap_or_default();
        let n = u32::try_from(payload.len())?;
        let head = wide(headers);
        ok(WinHttpSendRequest(
            request.0,
            head.as_ptr(),
            (head.len() - 1) as u32,
            if n == 0 { 0 } else { payload.as_ptr() as usize },
            n,
            n,
            0,
        ))?;
        ok(WinHttpReceiveResponse(request.0, 0))?;
        let mut buf = [0u16; 32];
        let mut size = 64;
        ok(WinHttpQueryHeaders(
            request.0,
            19,
            null(),
            buf.as_mut_ptr(),
            &mut size,
            0,
        ))?;
        let code = numeric_header(&buf[..size as usize / 2])?;
        if code != 200 {
            return Err(format!("HTTP {code}").into());
        }
        let mut bytes = [0u8; 16384];
        let mut total = 0usize;
        loop {
            if start.elapsed().as_secs() >= 120 {
                return Err("请求超过 120 秒".into());
            }
            let mut available = 0;
            ok(WinHttpQueryDataAvailable(request.0, &mut available))?;
            if available == 0 {
                break;
            }
            let mut got = 0;
            ok(WinHttpReadData(
                request.0,
                bytes.as_mut_ptr(),
                available.min(bytes.len() as u32),
                &mut got,
            ))?;
            if got == 0 {
                break;
            }
            total += got as usize;
            if total > 2 * 1024 * 1024 {
                return Err("响应超过 2 MiB".into());
            }
            receive(&bytes[..got as usize], millis())?;
        }
        Ok(millis())
    }
}
