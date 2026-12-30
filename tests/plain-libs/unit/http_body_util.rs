use super::*;
use bytes::Bytes;
#[tokio::test]
async fn collecting_one_chunk_keeps_its_storage_and_enforces_limits() {
    let bytes = Bytes::from(vec![9; 4096]);
    let pointer = bytes.as_ptr();
    let result = Full::new(bytes.clone()).collect().await.unwrap().to_bytes();
    assert_eq!(result.as_ptr(), pointer);
    assert!(
        Limited::new(Full::new(bytes.clone()), 4095)
            .collect()
            .await
            .is_err()
    );
    assert_eq!(
        Limited::new(Full::new(bytes), 4096)
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .len(),
        4096
    );
}

#[tokio::test]
async fn pinned_request_and_response_preserve_both_body_variants() {
    use crate::http::{Request, Response};
    use crate::http_body::Body;
    use std::marker::PhantomPinned;
    use std::pin::Pin;
    use std::task::{Context, Poll};

    struct Pinned(PhantomPinned);
    impl Body for Pinned {
        type Data = Bytes;
        type Error = std::io::Error;
        fn poll_frame(
            self: Pin<&mut Self>,
            _: &mut Context<'_>,
        ) -> Poll<Option<Result<crate::http_body::Frame<Bytes>, Self::Error>>> {
            Poll::Ready(Some(Err(std::io::Error::other("stream failure"))))
        }
    }
    type Mixed = Either<Full<Bytes>, Pinned>;
    let data = Bytes::from_static(b"body");
    let request = Request::new(Mixed::Left(Full::new(data.clone())));
    assert_eq!(request.size_hint().exact(), Some(4));
    assert_eq!(
        request.collect().await.unwrap().to_bytes().as_ptr(),
        data.as_ptr()
    );
    let response = Response::new(Mixed::Right(Pinned(PhantomPinned)));
    assert_eq!(
        response.collect().await.unwrap_err().to_string(),
        "stream failure"
    );
}

#[tokio::test]
async fn either_keeps_copy_and_polls_only_the_selected_future() {
    let value: Either<u8, u8> = Either::Left(7);
    let copy = value;
    assert_eq!(copy.into_inner(), value.into_inner());
    let left = Either::<_, std::future::Pending<i32>>::Left(async { 1 });
    let right = Either::<std::future::Pending<i32>, _>::Right(async { 2 });
    assert_eq!(left.await, 1);
    assert_eq!(right.await, 2);
}

#[test]
fn queued_buffers_advance_and_copy_across_frame_boundaries() {
    use bytes::Buf;
    use std::io::IoSlice;
    let mut queue = BufList::default();
    for bytes in [b"abc", b"def", b"ghi"] {
        queue.push(Bytes::from_static(bytes));
    }
    queue.advance(2);
    let mut slices = [IoSlice::new(&[]); 2];
    assert_eq!(queue.chunks_vectored(&mut slices), 2);
    assert_eq!(&*slices[0], b"c");
    assert_eq!(&*slices[1], b"def");
    assert_eq!(queue.copy_to_bytes(5), &b"cdefg"[..]);
    assert_eq!(queue.len(), 1);
    assert_eq!(queue.pop().unwrap(), &b"hi"[..]);
    assert!(!queue.has_remaining());
}
