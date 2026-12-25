//! A byte-oriented C boundary to the pinned SwiftPM library.
use std::ffi::c_void;
use std::io::{self, Read, Write};
use std::process::ExitCode;
use std::sync::mpsc;

type Reply = extern "C" fn(*mut c_void, i32, *const u8, isize);
type Response = Result<Vec<u8>, String>;

#[link(name = "SweetPadSwiftPM", kind = "static", modifiers = "-bundle")]
unsafe extern "C" {
    fn sweetpad_swiftpm_plan(
        data: *const u8,
        count: isize,
        context: *mut c_void,
        completion: Reply,
    );
    fn sweetpad_swiftpm_version(context: *mut c_void, completion: Reply);
}

extern "C" fn complete(context: *mut c_void, status: i32, data: *const u8, count: isize) {
    // Each Swift entry point calls back exactly once. Its bytes live for the callback.
    let sender = unsafe { Box::from_raw(context.cast::<mpsc::Sender<Response>>()) };
    let bytes = match usize::try_from(count) {
        Ok(0) => &[],
        Ok(n) if !data.is_null() => unsafe { std::slice::from_raw_parts(data, n) },
        _ => {
            let _ = sender.send(Err("SwiftPM returned an invalid buffer".to_owned()));
            return;
        }
    };
    let response = if status == 0 {
        Ok(bytes.to_vec())
    } else {
        Err(String::from_utf8_lossy(bytes).into_owned())
    };
    let _ = sender.send(response);
}

fn receive(start: impl FnOnce(*mut c_void, Reply)) -> Response {
    let (sender, receiver) = mpsc::channel::<Response>();
    start(Box::into_raw(Box::new(sender)).cast(), complete);
    receiver.recv().map_err(|error| error.to_string())?
}

/// Evaluate build-tool plugins for the targets in a serialized planning request.
pub fn plan(request: &[u8]) -> Response {
    // Swift copies the input before returning from this call.
    let count = isize::try_from(request.len()).map_err(|error| error.to_string())?;
    receive(|context, reply| unsafe {
        sweetpad_swiftpm_plan(request.as_ptr(), count, context, reply);
    })
}

/// The version reported by the SwiftPM library linked into this executable.
pub fn version() -> Result<String, String> {
    let bytes = receive(|context, reply| unsafe { sweetpad_swiftpm_version(context, reply) })?;
    String::from_utf8(bytes).map_err(|error| error.to_string())
}

/// Private subprocess entry point. The build planner removes signing credentials before spawning it.
#[must_use]
pub fn run(operation: &str) -> ExitCode {
    let result = match operation {
        "version" => version().map(|version| format!("{version}\n").into_bytes()),
        "plan" => {
            let mut input = Vec::new();
            io::stdin()
                .read_to_end(&mut input)
                .map_err(|error| error.to_string())
                .and_then(|_| plan(&input))
        }
        _ => Err(format!("unknown SwiftPM operation: {operation}")),
    };
    match result.and_then(|bytes| io::stdout().write_all(&bytes).map_err(|e| e.to_string())) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sweetpad: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{plan, version};

    #[test]
    fn a_failed_request_returns_control_to_rust() {
        assert!(plan(b"{").is_err());
        let pin: serde_json::Value =
            serde_json::from_str(include_str!("../../sweetpad-lib/ci/linux-toolchain.json"))
                .unwrap();
        assert_eq!(version().unwrap(), pin["swift"].as_str().unwrap());
    }
}
