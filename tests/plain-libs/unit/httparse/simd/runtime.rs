use super::*;
use crate::httparse::{Request, Status};

#[test]
fn short_requests_skip_simd_until_a_vector_fits() {
    for len in [14, 15, 16, 17, 31, 32] {
        let path = "/".repeat(len - 13);
        let request = format!("GET {path} HTTP/1.1\r\n\r\n");
        let remaining = request.len() - 4;
        let expected = if len < 16 {
            NOP
        } else {
            detect_runtime_feature()
        };
        assert_eq!(get_runtime_feature(remaining), expected);
        let mut parsed = Request::new(&mut []);
        assert_eq!(
            parsed.parse(request.as_bytes()),
            Ok(Status::Complete(request.len()))
        );
        assert_eq!(parsed.path, Some(path.as_str()));
    }
}
