#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::*;

const FRAME: Frame = Frame {
    scale: 1.0,
    origin: [0.0, 0.0],
    time: 0.0,
    seed: 7,
    linear: false,
};

fn off() -> Settings {
    Settings {
        slices: false,
        split: false,
        sort: false,
        scan: false,
        ..Settings::default()
    }
}

/// A w×h opaque image whose pixel i has grey level `level(i)`.
fn image(w: usize, h: usize, level: impl Fn(usize, usize) -> f32) -> Vec<f32> {
    let mut v = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let g = level(x, y);
            v.extend_from_slice(&[g, g, g, 1.0]);
        }
    }
    v
}

fn run(data: &mut [f32], w: usize, h: usize, s: &Settings, f: &Frame) {
    glitch(
        &mut Pixels {
            width: w,
            height: h,
            data,
        },
        s,
        f,
    )
    .unwrap();
}

#[test]
fn everything_off_changes_nothing() {
    let before = image(16, 9, |x, y| (x * 9 + y) as f32 / 200.0);
    let mut after = before.clone();
    run(&mut after, 16, 9, &off(), &FRAME);
    assert_eq!(before, after);
}

#[test]
fn defaults_are_deterministic() {
    let src = image(64, 48, |x, y| ((x * 7 + y * 3) % 50) as f32 / 50.0);
    let mut a = src.clone();
    let mut b = src.clone();
    let s = Settings {
        sort: true,
        ..Settings::default()
    };
    run(&mut a, 64, 48, &s, &FRAME);
    run(&mut b, 64, 48, &s, &FRAME);
    assert_eq!(a, b);
    assert_ne!(a, src);
}

#[test]
fn scanlines_darken_the_second_half_of_each_period() {
    let mut px = image(2, 8, |_, _| 1.0);
    let s = Settings {
        scan: true,
        scan_spacing: 4.0,
        scan_strength: 50.0,
        ..off()
    };
    run(&mut px, 2, 8, &s, &FRAME);
    let row = |y: usize| px[y * 2 * 4];
    assert_eq!([row(0), row(1), row(2), row(3)], [1.0, 1.0, 0.5, 0.5]);
    assert_eq!([row(4), row(5), row(6), row(7)], [1.0, 1.0, 0.5, 0.5]);
    assert_eq!(px[3], 1.0, "alpha is kept");
}

#[test]
fn scanlines_agree_between_a_tile_and_the_whole_frame() {
    let s = Settings {
        scan: true,
        scan_spacing: 5.0,
        ..off()
    };
    let f = Frame {
        scale: 1.5,
        ..FRAME
    };
    let mut whole = image(3, 20, |_, _| 0.8);
    run(&mut whole, 3, 20, &s, &f);
    let mut tile = image(3, 13, |_, _| 0.8);
    run(
        &mut tile,
        3,
        13,
        &s,
        &Frame {
            origin: [0.0, 7.0],
            ..f
        },
    );
    assert_eq!(&whole[7 * 3 * 4..], &tile[..]);
}

#[test]
fn sort_orders_a_run_and_leaves_pixels_outside_the_limits() {
    // One row: a bright pixel (outside the limits) then a run in reverse order.
    let levels = [0.95, 0.7, 0.6, 0.5, 0.4, 0.95];
    let mut px = image(6, 1, |x, _| levels[x]);
    let s = Settings {
        sort: true,
        sort_low: 25.0,
        sort_high: 80.0,
        sort_length: 2000.0,
        ..off()
    };
    run(&mut px, 6, 1, &s, &FRAME);
    let got: Vec<f32> = (0..6).map(|x| px[x * 4]).collect();
    assert_eq!(got, vec![0.95, 0.4, 0.5, 0.6, 0.7, 0.95]);

    let mut rev = image(6, 1, |x, _| levels[x]);
    run(
        &mut rev,
        6,
        1,
        &Settings {
            sort_reverse: true,
            ..s
        },
        &FRAME,
    );
    let got: Vec<f32> = (0..6).map(|x| rev[x * 4]).collect();
    assert_eq!(got, vec![0.95, 0.7, 0.6, 0.5, 0.4, 0.95]);
}

#[test]
fn sort_runs_stop_at_segment_boundaries_in_layer_units() {
    // Segments of 4 layer pixels: [0..4) and [4..8) sort separately.
    let levels = [0.7, 0.6, 0.5, 0.4, 0.7, 0.6, 0.5, 0.4];
    let mut px = image(8, 1, |x, _| levels[x]);
    let s = Settings {
        sort: true,
        sort_low: 0.0,
        sort_high: 100.0,
        sort_length: 4.0,
        ..off()
    };
    run(&mut px, 8, 1, &s, &FRAME);
    let got: Vec<f32> = (0..8).map(|x| px[x * 4]).collect();
    assert_eq!(got, vec![0.4, 0.5, 0.6, 0.7, 0.4, 0.5, 0.6, 0.7]);
}

#[test]
fn vertical_sort_works_on_columns() {
    let levels = [0.7, 0.5, 0.3];
    let mut px = image(2, 3, |_, y| levels[y]);
    let s = Settings {
        sort: true,
        sort_vertical: true,
        sort_low: 0.0,
        sort_high: 100.0,
        ..off()
    };
    run(&mut px, 2, 3, &s, &FRAME);
    let col: Vec<f32> = (0..3).map(|y| px[y * 2 * 4]).collect();
    assert_eq!(col, vec![0.3, 0.5, 0.7]);
}

#[test]
fn split_moves_red_and_blue_apart_and_keeps_green() {
    // A white column at x = 4 on transparent black.
    let mut px = vec![0.0; 9 * 4];
    px[4 * 4..4 * 4 + 4].copy_from_slice(&[1.0, 1.0, 1.0, 1.0]);
    let s = Settings {
        split: true,
        split_distance: 2.0,
        split_angle: 0.0,
        ..off()
    };
    run(&mut px, 9, 1, &s, &FRAME);
    let at = |x: usize| [px[x * 4], px[x * 4 + 1], px[x * 4 + 2], px[x * 4 + 3]];
    assert_eq!(
        at(2),
        [1.0, 0.0, 0.0, 1.0],
        "red comes from 2 pixels to the right"
    );
    assert_eq!(at(4), [0.0, 1.0, 0.0, 1.0], "green stays");
    assert_eq!(
        at(6),
        [0.0, 0.0, 1.0, 1.0],
        "blue comes from 2 pixels to the left"
    );
}

#[test]
fn slices_follow_the_amount() {
    let src = image(40, 40, |x, _| x as f32 / 40.0);
    let mut none = src.clone();
    run(
        &mut none,
        40,
        40,
        &Settings {
            slices: true,
            slice_amount: 0.0,
            ..off()
        },
        &FRAME,
    );
    assert_eq!(none, src);

    let mut all = src.clone();
    let s = Settings {
        slices: true,
        slice_amount: 100.0,
        slice_shift: 20.0,
        slice_height: 5.0,
        ..off()
    };
    run(&mut all, 40, 40, &s, &FRAME);
    assert_ne!(all, src);
    // Every row of a band moves by the same amount.
    for y in 0..5 {
        assert_eq!(&all[y * 160..y * 160 + 160], &all[0..160]);
    }
}

#[test]
fn pattern_changes_with_variation_and_with_time_steps_when_animated() {
    let s = Settings {
        slices: true,
        slice_amount: 50.0,
        slice_height: 3.0,
        ..off()
    };
    let src = image(30, 30, |x, y| ((x + y) % 10) as f32 / 10.0);
    let render = |s: &Settings, f: &Frame| {
        let mut px = src.clone();
        run(&mut px, 30, 30, s, f);
        px
    };
    assert_ne!(
        render(&s, &FRAME),
        render(
            &Settings {
                variation: 1,
                ..s.clone()
            },
            &FRAME
        )
    );

    let still = render(&s, &FRAME);
    assert_eq!(
        still,
        render(&s, &Frame { time: 3.0, ..FRAME }),
        "not animated: time does nothing"
    );

    let anim = Settings {
        animate: true,
        rate: 12.0,
        ..s
    };
    let t = |time: f64| render(&anim, &Frame { time, ..FRAME });
    assert_eq!(t(0.0), t(0.05), "same step (0.6 of a step)");
    assert_ne!(t(0.0), t(0.1), "next step");
}

#[test]
fn hostile_input_does_not_panic_and_stays_finite() {
    let mut px = [f32::NAN, f32::INFINITY, -1.0, 2.0].repeat(25);
    let s = Settings {
        sort: true,
        ..Settings::default()
    };
    let f = Frame {
        time: f64::NAN,
        seed: u64::MAX,
        ..FRAME
    };
    run(&mut px, 5, 5, &s, &f);
    assert!(px.iter().all(|v| v.is_finite()));
    assert!(px.chunks(4).all(|p| (0.0..=1.0).contains(&p[3])));
}

#[test]
fn bad_buffers_and_scales_are_errors() {
    let mut short = vec![0.0; 10];
    assert!(
        glitch(
            &mut Pixels {
                width: 4,
                height: 4,
                data: &mut short
            },
            &off(),
            &FRAME
        )
        .is_err()
    );
    let mut ok = vec![0.0; 16];
    for scale in [0.0, -1.0, f64::NAN] {
        assert!(
            glitch(
                &mut Pixels {
                    width: 2,
                    height: 2,
                    data: &mut ok
                },
                &off(),
                &Frame { scale, ..FRAME }
            )
            .is_err()
        );
    }
    let mut empty: Vec<f32> = vec![];
    assert!(
        glitch(
            &mut Pixels {
                width: 0,
                height: 0,
                data: &mut empty
            },
            &Settings::default(),
            &FRAME
        )
        .is_ok()
    );
}

#[test]
fn settings_read_the_manifest_defaults() {
    let manifest = include_str!("../craft-plugin.toml");
    let mut values = craft_guest::Values::new();
    // Pull each `key` and its `default` out of the manifest's form.
    let mut key: Option<String> = None;
    for line in manifest.lines().map(str::trim) {
        if let Some(k) = line
            .strip_prefix("key = \"")
            .and_then(|r| r.strip_suffix('"'))
        {
            key = Some(k.to_string());
        } else if let (Some(k), Some(d)) = (&key, line.strip_prefix("default = ")) {
            let v: craft_guest::Value = craft_guest::serde_json::from_str(d).unwrap();
            values.insert(k.clone(), v);
        }
    }
    let got = settings(&craft_guest::Params(&values)).unwrap();
    assert_eq!(got, Settings::default());
}
