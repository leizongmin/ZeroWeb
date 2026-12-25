//! IpcShadow/Option 字段 bincode 回环钉测（tag=2 越界复现尝试）
//! 场景：15257af98 给 IpcShadow 新增 inset/clip/clip_out（serde(default)）——
//! bincode 1.x 非自描述：serde(default) 对缺字段帧无效；验证新结构体回环 +
//! Option tag 行为（IpcRect Option 嵌套）。
use zero_protocol::paint_snapshot::{IpcColor, IpcRect, IpcShadow};

fn test_rect(v: f32) -> IpcRect {
    IpcRect {
        x: v,
        y: v,
        width: v * 2.0,
        height: v * 2.0,
    }
}

#[test]
fn test_ipc_shadow_bincode_roundtrip() {
    // 新形态（全字段）
    let s_full = IpcShadow {
        rect: test_rect(1.0),
        color: IpcColor {
            a: 255,
            b: 30,
            g: 20,
            r: 10,
        },
        offset_x: 1.0,
        offset_y: 2.0,
        blur_radius: 4.0,
        spread_radius: 1.0,
        inset: true,
        clip: Some(test_rect(3.0)),
        clip_out: Some(test_rect(5.0)),
    };
    let bytes = bincode::serialize(&s_full).expect("serialize full");
    let back: IpcShadow = bincode::deserialize(&bytes).expect("deserialize full");
    assert!(back.inset && back.clip.is_some());

    // None 形态
    let s_none = IpcShadow {
        rect: test_rect(2.0),
        color: IpcColor {
            a: 128,
            b: 0,
            g: 0,
            r: 0,
        },
        offset_x: 0.0,
        offset_y: 0.0,
        blur_radius: 2.0,
        spread_radius: 0.0,
        inset: false,
        clip: None,
        clip_out: None,
    };
    let bytes2 = bincode::serialize(&s_none).expect("serialize none");
    let back2: IpcShadow = bincode::deserialize(&bytes2).expect("deserialize none");
    assert_eq!(back2.blur_radius, 2.0);

    // Vec 批量（shadows: Vec<IpcShadow> 实际载荷形态）
    let vec_bytes = bincode::serialize(&vec![s_full, s_none]).expect("serialize vec");
    let vec_back: Vec<IpcShadow> = bincode::deserialize(&vec_bytes).expect("deserialize vec");
    assert_eq!(vec_back.len(), 2);
}

#[test]
fn test_ipc_shadow_option_field_bincode_behavior() {
    // bincode 对 Option<IpcRect> 的 tag 行为验证（tag 只应 0/1——tag=2 即越界）
    use zero_protocol::paint_snapshot::IpcRect;
    let with_val = Some(IpcRect {
        x: 1.0,
        y: 2.0,
        width: 3.0,
        height: 4.0,
    });
    let bytes = bincode::serialize(&with_val).expect("serialize option");
    println!("Option Some serialized bytes: {}", bytes.len());
    // 枚举/Option tag 越界复现尝试：手工构造 tag=2 字节流按 Option 解
    let mut bad = bytes.clone();
    bad[0] = 2;
    let r: Result<Option<IpcRect>, _> = bincode::deserialize(&bad);
    println!("tag=2 deserialize result: {:?}", r.map(|o| o.is_some()));
}
