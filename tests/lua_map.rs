#![cfg(all(windows, feature = "lua"))]
mod lua_world;
use lua_world::{World, trigger};
use winmm::lua::map::Graph;

fn island() -> Graph {
    let mut g = Graph::new(8);
    for id in 1..=6 {
        g.state(id, id == 5);
    }
    for (a, b) in [(1, 3), (1, 2), (1, 2), (2, 4), (3, 4), (1, 5), (1, 4)] {
        g.edge(a, b, b == 4 && a == 1);
        g.edge(b, a, b == 4 && a == 1);
    }
    g
}

#[test]
fn routes_and_parts() {
    let (w, vm) = World::new(&[(
        "map.lua",
        "local ids={6,4,3,1,1,5,7} function parts() return hoi4.regions(ids) end",
    )]);
    w.map.replace(Some(island));
    for q in [
        "table.concat(hoi4.neighbours(1), ',') == '2,3'",
        "table.concat(hoi4.neighbours(1,true), ',') == '2,3,4,5'",
        "table.concat(hoi4.path(1,4), ',') == '1,2,4'",
        "hoi4.path(1,4,function(i) if i~=2 then return 1 end end)[2]==3",
        "hoi4.path(1,4,function(i) return i==2 and 2 or 0.5 end)[2]==3",
        "hoi4.path(1,4,function() return nil end)==nil",
        "hoi4.path(1,6)==nil and #hoi4.path(6,6)==1 and hoi4.path(1,5)==nil",
        "local r=parts() return #r==3 and table.concat(r[1],',')=='1,3,4' and r[2][1]==5 and r[3][1]==6",
        "#hoi4.regions({1,4,6})==3 and #hoi4.regions({})==0",
        "hoi4.distance(1,4)==7.5 and hoi4.distance(1,7)==nil",
        "hoi4.distance(-1,1)==nil and hoi4.distance(1.5,2)==nil and #hoi4.neighbours(4294967297)==0 and not hoi4.path(0,4)",
    ] {
        assert!(trigger(&vm, q), "{q} {}", w.log());
    }
    assert_eq!(w.log(), "");
}

#[test]
fn a_bad_cost_stops_only_this_call() {
    let (w, vm) = World::new(&[]);
    w.map.replace(Some(island));
    for (body, why) in [
        ("error('bad toll')", "bad toll"),
        ("return -1", "nonnegative"),
        ("return '2'", "nonnegative"),
        ("while true do end", "too many steps"),
    ] {
        assert!(!trigger(
            &vm,
            &format!("hoi4.path(1,4,function(i) {body} end)")
        ));
        let log = w.log();
        assert!(log.contains(why), "{log}");
        assert!(trigger(&vm, "#hoi4.path(1,4)==3"));
    }
}

fn large() -> Graph {
    let mut g = Graph::new(3001);
    for i in 1..=3000 {
        g.state(i, false);
        if i > 1 {
            g.edge(i - 1, i, false);
            g.edge(i, i - 1, false);
        }
    }
    g
}

#[test]
fn three_thousand_states() {
    let (w, vm) = World::new(&[]);
    w.map.replace(Some(large));
    let now = std::time::Instant::now();
    assert!(
        trigger(
            &vm,
            "local p=hoi4.path(1,3000) return #p==3000 and #hoi4.regions(p)[1]==3000"
        ),
        "{}",
        w.log()
    );
    let elapsed = now.elapsed();
    println!("Build graph, path and regions via Lua: {elapsed:?}");
    assert!(elapsed < std::time::Duration::from_millis(20));
    assert!(!trigger(
        &vm,
        "for i=1,150 do hoi4.path(1,3000) end return true"
    ));
    assert!(w.log().contains("too many steps"));
}

#[test]
fn the_example_mod_finds_a_detour_and_a_breakaway_island() {
    let (w, vm) = World::new(&[
        (
            "road.lua",
            include_str!("../examples/lua/hse_council/common/lua/road.lua"),
        ),
        (
            "split.lua",
            include_str!("../examples/lua/hse_council/common/lua/split.lua"),
        ),
    ]);
    w.map.replace(Some(island));
    assert!(trigger(
        &vm,
        "road(1,4)==2 and road(1,4,2)==3 and road(1,6)==nil"
    ));
    assert!(trigger(
        &vm,
        "local h,r=split({6,1,2}) return #h==2 and r[1][1]==6"
    ));
    assert_eq!(w.log(), "");
}
