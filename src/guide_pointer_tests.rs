use super::*;

fn layout() -> Layouts {
    let mut targets = Targets::new();
    add(
        &mut targets,
        "\u{feff}orders 1920 1080 800 520 320 40 # fixed\norders 2560 1440 1120 700 320 40",
    )
    .unwrap();
    targets.remove("orders").unwrap()
}

fn initial() -> Sample {
    Sample {
        window: 4,
        origin: [-1920, 40],
        size: [1920, 1080],
        cursor: [60, 90],
        stamp: 10,
    }
}

#[test]
fn one_named_control_at_exact_client_size_only() {
    let mut targets = Targets::from([("orders".to_string(), layout())]);
    assert_eq!(
        targets["orders"].fixed.get(&[2560, 1440]),
        Some(&[1280, 720])
    );
    assert_eq!(
        targets["orders"].fixed.get(&[1920, 1080]),
        Some(&[960, 540])
    );
    assert!(!targets["orders"].fixed.contains_key(&[1920, 1200]));
    let p = initial().screen([960, 540]).unwrap();
    assert_eq!([p.x, p.y], [-960, 580]);
    assert!(initial().screen([1920, 0]).is_none());
    for row in [
        "orders 1920 1080 10 10 1 1",
        "unknown 1920 1080 -1 0 1 1",
        "x 1920 1080 1910 0 11 1",
        "x 1920 1080 0 1080 1 1",
        "x 1920 1080 0 0 1 0",
        "x 1920 1080 0 0 1 1 extra",
        "x 1920 1080 2147483647 0 1 1",
        "x 1920 1080 0 0 1",
    ] {
        assert!(add(&mut targets, row).is_err(), "{row}");
    }
}

#[test]
fn only_an_open_lesson_with_one_known_button_can_request_travel() {
    let targets = Targets::from([("orders".to_string(), layout())]);
    let flag = |name: &str| flags::Flag {
        token: 7,
        name: name.into(),
        value: 1,
    };
    let open = || flag(OPEN);
    let go = || flag("hse_guide_to_orders");
    assert!(matches!(order(&[go()], &targets), Order::Off));
    assert!(matches!(order(&[open()], &targets), Order::Ready));
    assert!(matches!(
        order(&[open(), go()], &targets),
        Order::Point(7, _)
    ));
    assert!(matches!(
        order(&[open(), go(), flag("hse_guide_to_second")], &targets),
        Order::Off
    ));
    assert!(matches!(
        order(&[open(), flag("hse_guide_to_missing")], &targets),
        Order::Off
    ));
}

#[test]
fn eased_travel_stops_at_the_button_and_a_held_order_does_not_repeat() {
    let layouts = layout();
    let go = || Order::Point(7, &layouts);
    let mut guide = Guide::default();
    let start = Instant::now();
    let mut cursor = initial();
    // A held request in a loaded save must not even sample the desktop.
    assert!(guide.advance(go(), start, || panic!()).is_none());
    guide.advance(Order::Ready, start, || Some(cursor));
    assert!(guide.advance(go(), start, || Some(cursor)).is_none());
    let mut path = vec![];
    for frame in 1..=6 {
        let (before, next, goal) = guide
            .advance(go(), start + Duration::from_millis(frame * 150), || {
                Some(cursor)
            })
            .unwrap();
        assert_eq!(before, cursor);
        assert_eq!(goal, [960, 540]);
        assert!(next[0] > cursor.cursor[0] && next[1] > cursor.cursor[1]);
        path.push(next);
        cursor.cursor = next;
    }
    assert_eq!(path[2], [510, 315]);
    assert_eq!(path[5], [960, 540]);
    assert!(path[0][0] - 60 < path[2][0] - path[1][0]);
    assert_eq!(path[0][0] - 60, 960 - path[4][0]);
    assert!(
        guide
            .advance(go(), start + TRAVEL + SCAN, || panic!())
            .is_none()
    );
}

#[test]
fn interruption_never_warps_back_or_restarts_while_the_request_is_held() {
    let layouts = layout();
    let go = || Order::Point(7, &layouts);
    let start = Instant::now();
    let now = start + Duration::from_millis(100);
    for cause in [
        "mouse", "input", "escape", "window", "origin", "resize", "stall", "leave", "another",
        "close", "load",
    ] {
        let mut guide = Guide::default();
        let mut cursor = initial();
        guide.advance(Order::Ready, start, || Some(cursor));
        guide.advance(go(), start, || Some(cursor));
        cursor.cursor = guide.advance(go(), now, || Some(cursor)).unwrap().1;
        let mut time = now + SCAN;
        let mut seen = cursor;
        let mut command = go();
        match cause {
            "mouse" => seen.cursor[0] += 1,
            "input" => seen.stamp += 1,
            "escape" => (), // input() refuses a sample on Escape, focus loss or a held button.
            "window" => seen.window += 1,
            "origin" => seen.origin[0] += 1,
            "resize" => seen.size = [2560, 1440],
            "stall" => time += MAX_GAP,
            "leave" => command = Order::Off,
            "another" => command = Order::Point(8, &layouts),
            "close" => command = Order::Off,
            "load" => guide = Guide::default(),
            _ => unreachable!(),
        }
        assert!(
            guide
                .advance(command, time, || (cause != "escape").then_some(seen))
                .is_none(),
            "{cause}"
        );
        assert!(
            guide.advance(go(), time + SCAN, || panic!()).is_none(),
            "{cause}"
        );
        guide.advance(Order::Ready, time + SCAN, || Some(cursor));
        guide.advance(go(), time + SCAN, || Some(cursor));
        assert!(
            guide
                .advance(go(), time + SCAN * 2, || Some(cursor))
                .is_some(),
            "{cause}"
        );
    }
}

#[test]
fn opening_click_must_be_released_and_the_cue_cannot_override_new_input() {
    let layouts = layout();
    let go = || Order::Point(7, &layouts);
    let mut guide = Guide::default();
    let start = Instant::now();
    let cursor = initial();
    // A held opening click denies a sample, then the release is seen before
    // the next cue. A cancelled gesture cannot arm itself from a held target.
    guide.advance(Order::Ready, start, || None);
    guide.advance(Order::Ready, start + Duration::from_millis(16), || {
        Some(cursor)
    });
    guide.advance(go(), start + Duration::from_millis(32), || Some(cursor));
    assert!(guide.advance(go(), start + SCAN, || Some(cursor)).is_some());
    for last in [
        None,
        Some(Sample {
            stamp: cursor.stamp + 1,
            ..cursor
        }),
        Some(Sample {
            cursor: [61, 90],
            ..cursor
        }),
    ] {
        guide.advance(Order::Ready, start, || Some(cursor));
        assert!(guide.advance(go(), start + SCAN, || last).is_none());
        assert!(guide.advance(go(), start + SCAN * 2, || panic!()).is_none());
    }
}

#[test]
fn idle_after_escape_cannot_rearm_a_delayed_cue() {
    let layouts = layout();
    let go = || Order::Point(7, &layouts);
    let start = Instant::now();
    let cursor = initial();
    for interrupted in [
        None, // Escape held or focus lost
        Some(Sample {
            stamp: cursor.stamp + 1,
            ..cursor
        }), // input between two samples
        Some(Sample {
            cursor: [61, 90],
            ..cursor
        }),
    ] {
        let mut guide = Guide::default();
        guide.advance(Order::Ready, start, || Some(cursor));
        guide.advance(Order::Ready, start + SCAN, || interrupted);
        let idle = interrupted.unwrap_or(cursor);
        guide.advance(Order::Ready, start + SCAN * 2, || Some(idle));
        guide.advance(go(), start + SCAN * 3, || Some(idle));
        assert!(
            guide
                .advance(go(), start + SCAN * 4, || Some(idle))
                .is_none()
        );
        guide.advance(Order::Off, start + SCAN * 5, || None);
        guide.advance(Order::Ready, start + SCAN * 6, || Some(idle));
        guide.advance(go(), start + SCAN * 7, || Some(idle));
        assert!(
            guide
                .advance(go(), start + SCAN * 8, || Some(idle))
                .is_some()
        );
    }
}

fn cue() -> Named {
    Named {
        window: "army".into(),
        button: "raise".into(),
        travel: Duration::from_millis(400),
    }
}

#[test]
fn live_alias_wins_without_discarding_old_sizes() {
    let mut t = Targets::from([("orders".to_string(), layout())]);
    parse(&mut t, "\u{feff}orders ArmyWindow raise # new", true).unwrap();
    let target = t["orders"].live.as_ref().unwrap();
    assert_eq!(
        (&*target.window, &*target.button, target.travel),
        ("ArmyWindow", "raise", TRAVEL)
    );
    assert_eq!(t["orders"].fixed.len(), 2);
    for invalid in [
        "orders other another",
        "new win",
        "new win ok extra",
        "BAD win ok",
        "bad win a\0b",
    ] {
        assert!(parse(&mut t, invalid, true).is_err());
    }
    assert!(
        check("# first\nok win button\nok win target", true)
            .unwrap_err()
            .starts_with("line 3:")
    );
}

#[test]
fn live_motion_follows_a_scrolling_row_and_a_moving_panel_until_arrival() {
    let mut g = Guide::default();
    let mut mouse = initial();
    let now = Instant::now();
    g.advance(Order::Ready, now, || Some(mouse));
    // The row slides up 20 and the window slides right 40 every frame.
    for i in 0..=4 {
        let to = [300 + 40 * i, 300 - 20 * i];
        let result = g.live(
            now + Duration::from_millis(i as u64 * 100),
            7,
            &cue(),
            Some(mouse),
            |_| Hit::At(to),
        );
        if i == 0 {
            assert!(result.is_none());
            continue;
        }
        let (_, next, goal) = result.unwrap();
        assert_eq!(goal, to);
        if i == 2 {
            assert_eq!(next, [220, 175]);
        }
        mouse.cursor = next;
    }
    assert_eq!(mouse.cursor, [460, 220]);
    assert!(g.flight.is_none());
    assert!(
        g.live(now + TRAVEL, 7, &cue(), Some(mouse), |_| panic!())
            .is_none()
    );
}

#[test]
fn opening_wait_expires_once_and_never_steals_control() {
    let now = Instant::now();
    let mouse = initial();
    for cause in [
        "opens",
        "timeout",
        "covered",
        "changed",
        "mouse",
        "escape",
        "hidden mid-flight",
    ] {
        let mut g = Guide::default();
        g.advance(Order::Ready, now, || Some(mouse));
        assert!(g.live(now, 7, &cue(), Some(mouse), |_| Hit::Wait).is_none());
        let almost = now + OPENING - Duration::from_millis(1);
        let mut seen = mouse;
        if cause == "mouse" {
            seen.cursor[0] += 1;
        }
        let sample = (cause != "escape").then_some(seen);
        let token = if cause == "changed" { 8 } else { 7 };
        let at = if cause == "timeout" {
            now + OPENING
        } else {
            almost
        };
        assert!(
            g.live(at, token, &cue(), sample, |_| {
                if cause == "covered" {
                    Hit::Skip("covered")
                } else {
                    Hit::At([600, 300])
                }
            })
            .is_none()
        );
        let next = g.live(at + SCAN, token, &cue(), Some(mouse), |_| {
            if cause == "hidden mid-flight" {
                Hit::Wait
            } else {
                Hit::At([600, 300])
            }
        });
        assert_eq!(next.is_some(), cause == "opens", "{cause}");
        if cause != "opens" {
            assert!(g.ready.is_none() && g.flight.is_none(), "{cause}");
        }
    }
}
