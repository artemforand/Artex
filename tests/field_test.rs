use pocketnodes::app::eval_field;

#[test]
fn field_math() {
    assert_eq!(eval_field(200.0, "/2"), Some(100.0));
    assert_eq!(eval_field(200.0, "-5"), Some(-5.0));
    assert_eq!(eval_field(0.0, "2+3*4"), Some(14.0));
    assert_eq!(eval_field(1.0, "/0"), None);
}

#[test]
fn keyboard_request_is_encoded() {
    use pocketnodes::platform::{android::encode_request, Request};
    let b = encode_request(&Request::Inline {
        mode: "num",
        value: "84".into(),
        bottom: 0.5,
    });
    assert_eq!(b, b"N\x1fnum\x1f0.5\x1f84");
}
