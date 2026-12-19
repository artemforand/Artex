use pocketnodes::scene::model::*;

fn node(id: &str, elems: Vec<Element>) -> Node {
    Node {
        id: id.into(),
        name: id.into(),
        elems,
        ..Default::default()
    }
}

#[test]
fn params_and_scale() {
    let btn = node(
        "button",
        vec![
            Element {
                id: "bg".into(),
                ty: ElemType::Image,
                text: "res/images/btn.png".into(),
                w: 100.0,
                h: 40.0,
                ..Default::default()
            },
            Element {
                id: "icon".into(),
                ty: ElemType::Image,
                text: "{icon}".into(),
                parent: "bg".into(),
                x: 10.0,
                y: 5.0,
                w: 20.0,
                h: 20.0,
                ..Default::default()
            },
            Element {
                id: "t".into(),
                ty: ElemType::Text,
                text: "{label}".into(),
                x: 30.0,
                y: 5.0,
                w: 60.0,
                h: 30.0,
                ..Default::default()
            },
        ],
    );
    let params = btn.template_params(&["score".to_string()]);
    assert_eq!(
        params,
        vec![("icon".to_string(), true), ("label".to_string(), false)]
    );

    let inst = Element {
        id: "i1".into(),
        ty: ElemType::Instance,
        source: "button".into(),
        x: 10.0,
        y: 10.0,
        scale_x: 2.0,
        scale_y: 1.0,
        overrides: vec![
            ("icon".into(), "res/images/shop.png".into()),
            ("label".into(), "Магазин".into()),
        ],
        ..Default::default()
    };
    let menu = node("menu", vec![inst]);
    let out = menu.expand_instances(&[btn, menu.clone()], 0);
    let ic = out.elems.iter().find(|e| e.id == "i1_icon").unwrap();
    assert_eq!(ic.text, "res/images/shop.png");
    assert_eq!(ic.w, 40.0);
    assert_eq!(ic.h, 20.0);
    let t = out.elems.iter().find(|e| e.id == "i1_t").unwrap();
    assert_eq!(t.text, "Магазин");
    let anchor = out.elems.iter().find(|e| e.id == "i1").unwrap();
    assert_eq!((anchor.w, anchor.h), (200.0, 40.0));
}
