//! The Lua bridge in a made-up game: what a mod may do, and what it may not.
#![cfg(all(windows, feature = "lua"))]

#[path = "lua_world.rs"]
mod lua_world;

use lua_world::{GERMANY, World, effect, trigger};
use winmm::lua::Vm;

#[test]
fn a_decision_calls_a_function_that_reads_one_variable_and_writes_another() {
    let (world, vm) = World::new(&[(
        "reward.lua",
        "function reward()\n  hoi4.set('gold', hoi4.get('mines') * 1.5 + 2)\nend",
    )]);
    world.set(GERMANY, "mines", 7);
    effect(&vm, "reward");
    assert_eq!(world.get(GERMANY, "gold"), 1_250_000);
    effect(&vm, "hoi4.set('gold', hoi4.get('gold') + 1)");
    assert_eq!(world.get(GERMANY, "gold"), 1_350_000);
    assert_eq!(world.log(), "");
}

#[test]
fn a_trigger_answers_and_changes_nothing() {
    let (world, vm) = World::new(&[("a.lua", "function rich() return hoi4.get('gold') > 10 end")]);
    assert!(!trigger(&vm, "rich"));
    world.set(GERMANY, "gold", 11);
    assert!(trigger(&vm, "rich"));
    assert!(trigger(&vm, "hoi4.get('gold') == 11"));
    assert!(trigger(&vm, "local g = hoi4.get('gold') return g > 5 and hoi4.country('THIS') == 'GER'"));
    assert!(!trigger(&vm, "nil"));
    assert!(!trigger(&vm, "hoi4.trigger.has_country_flag('war')"));
    world.set(GERMANY, "flag war", 1);
    assert!(trigger(&vm, "hoi4.trigger.has_country_flag('war')"));
    assert_eq!(world.log(), "");
    for text in ["hoi4.set('gold', 1)", "hoi4.effect.add_stability(1)", "hoi4.random(3)"] {
        assert!(!trigger(&vm, text), "{text}");
        assert!(world.log().contains("a trigger may only look"));
    }
    assert_eq!(world.get(GERMANY, "gold"), 1_100_000);
}

#[test]
fn script_steps_into_scopes_and_back() {
    let (world, vm) = World::new(&[(
        "a.lua",
        "function best()
           local best, most
           hoi4.each('owned_state', 'is_core_of = ROOT', function()
             local value = hoi4.get('factories')
             if not most or value > most then best, most = hoi4.state('THIS'), value end
           end)
           hoi4.set('best', best)
           hoi4.scope(best, function() hoi4.set('chosen', 1) end)
           return best
         end
         function big() local found = false
           hoi4.each('owned_state', function() found = hoi4.get('factories') > 10 return found end)
           return found
         end",
    )]);
    effect(&vm, "best");
    assert_eq!(world.get(GERMANY, "best"), 65 * 100_000);
    assert_eq!(world.get(65, "chosen"), 100_000);
    assert_eq!(world.get(64, "chosen"), 0);
    let limit = "every_owned_state = { limit = { is_core_of = ROOT } log = \"lua: @call\" }";
    assert_eq!(world.ran.borrow()[0], (GERMANY, limit.to_owned()));
    assert!(trigger(&vm, "big"));
    assert_eq!(world.log(), "");
    // An error inside a scope ends the whole call and names its line.
    effect(&vm, "hoi4.each('owned_state', function() hoi4.set('x', 1) error('no') end)");
    assert_eq!(world.log(), "common/decisions/test.txt line 12:1: no");
    assert_eq!((world.get(64, "x"), world.get(65, "x")), (100_000, 0));
    assert!(!vm.busy());
}

#[test]
fn lua_values_become_script() {
    let (world, vm) = World::new(&[]);
    effect(&vm, "hoi4.effect.add_stability(0.1)");
    effect(&vm, "hoi4.effect.set_country_flag{ flag = 'war', value = 2, days = 30 }");
    effect(&vm, "hoi4.effect.country_event({ id = 'zin.4', hidden = true, tags = { 'GER', 'FRA' } })");
    effect(&vm, "hoi4.set('target', 'FROM')");
    effect(&vm, "hoi4.effect.custom_effect_tooltip('two \"words\"')");
    effect(&vm, "hoi4.effect('add_political_power = 5 log = done')");
    let ran: Vec<String> = world.ran.borrow().iter().map(|(_, text)| text.clone()).collect();
    assert_eq!(ran, [
        "add_stability = 0.1",
        "set_country_flag = { days = 30 flag = war value = 2 }",
        "country_event = { hidden = yes id = zin.4 tags = { GER FRA } }",
        "set_variable = { target = FROM }",
        "custom_effect_tooltip = \"two \\\"words\\\"\"",
        "add_political_power = 5 log = done",
    ]);
    assert_eq!(world.log(), "");
}

#[test]
fn an_error_names_file_and_line_and_the_game_goes_on() {
    let (world, vm) = World::new(&[
        ("bad.lua", "x = = 1"),
        ("good.lua", "function good() hoi4.set('a', 1) end\nfunction wrong()\n  local t\n  return t.x\nend"),
        ("good2.lua", "function good() hoi4.set('a', 2) end"),
    ]);
    let log = world.log();
    assert!(log.contains("common/lua/bad.lua:1: unexpected symbol near '='"), "{log}");
    assert!(log.contains("good2.lua: 'good' replaces the one of common/lua/good.lua"), "{log}");
    effect(&vm, "good");
    assert_eq!(world.get(GERMANY, "a"), 200_000);
    for (text, reason) in [
        ("wrong", "common/lua/good.lua:4: attempt to index a nil value (local 't')"),
        ("missing", "common/decisions/test.txt line 12:1: attempt to call a nil value (global 'missing')"),
        ("hoi4.set('a', 'b' .. nil)", "attempt to concatenate a nil value"),
        ("hoi4.get('no?')", "common/decisions/test.txt line 12:1: the game does not understand the variable 'no?'"),
        ("hoi4.effect('broken = 1')", "line 12:1: the game does not understand: broken = 1"),
        ("hoi4.get('a b')", "line 12:1: not a variable name: a b"),
        ("hoi4.set('a', 1/0)", "does not fit into a variable: inf"),
        ("hoi4.set('a', 0/0)", "does not fit into a variable"),
    ] {
        effect(&vm, text);
        let log = world.log();
        assert!(log.contains(reason), "{text}: {log}");
        assert!(!log.contains("traceback"), "{log}");
    }
    effect(&vm, "good");
    assert_eq!(world.get(GERMANY, "a"), 200_000);
}

#[test]
fn nothing_outside_the_game_can_be_reached() {
    let (world, vm) = World::new(&[]);
    for name in [
        "io", "os", "debug", "package", "require", "load", "loadstring", "loadfile", "dofile", "coroutine",
        "collectgarbage", "rawset", "rawget", "_G", "string.dump", "math.random", "math.sin", "math.exp",
    ] {
        assert!(trigger(&vm, &format!("{name} == nil")), "{name}");
    }
    for text in [
        "string.format('%p', {})", "setmetatable({}, { __gc = print })", "('x'):rep(1e9)",
        "string.format('%-20p', {})",
    ] {
        effect(&vm, text);
        assert_ne!(world.log(), "", "{text}");
    }
    assert!(trigger(&vm, "tostring({}) == 'table' and tostring(print) == 'function'"));
    assert!(trigger(&vm, "string.format('%s %d %%p', {}, 3) == 'table 3 %p'"));
}

#[test]
fn an_endless_loop_stops_at_the_same_step_and_cannot_be_caught() {
    let (world, vm) = World::new(&[]);
    let mut ends = Vec::new();
    for before in ["true", "1 + 1 == 2", "tostring(5) == '5'"] {
        assert!(trigger(&vm, before));
        effect(&vm, "local n = 0 while true do n = n + 1 hoi4.set('n', n) end");
        let log = world.log();
        assert!(log.contains("line 12:1: stopped, too many steps in one call"), "{log}");
        ends.push(world.get(GERMANY, "n"));
    }
    assert!(ends[0] > 100 * 100_000 && ends.iter().all(|end| *end == ends[0]), "{ends:?}");
    effect(&vm, "pcall(function() while true do end end) hoi4.set('after', 1)");
    assert!(world.log().contains("stopped"));
    assert_eq!(world.get(GERMANY, "after"), 0);
    effect(&vm, "local t = {} for i = 1, 100 do t[i] = ('x'):rep(1000000) .. i end");
    assert!(world.log().contains("not enough memory"));
    effect(&vm, "hoi4.set('after', 1)");
    assert_eq!((world.get(GERMANY, "after"), world.log().as_str()), (100_000, ""));
}

#[test]
fn nothing_is_remembered_between_calls() {
    let (world, vm) = World::new(&[(
        "a.lua",
        "local count = 0
         local list = { 1, 2 }
         WEIGHTS = { b = 2, a = 1 }
         Unit = {} Unit.__index = Unit
         function Unit.new(n) return setmetatable({ n = n }, Unit) end
         function Unit:twice() return self.n * 2 end
         function step() count = count + 1 hoi4.set('count', count) end
         function grow() list[#list + 1] = 3 end
         function sum() local s = '' for k, v in pairs(WEIGHTS) do s = s .. k .. v end return s == 'a1b2' end
         function class() return Unit.new(4):twice() == 8 and #list == 2 and list[2] == 2 end",
    )]);
    effect(&vm, "step");
    assert!(world.log().contains("the local 'count' was changed and is set back"));
    effect(&vm, "step");
    assert_eq!((world.get(GERMANY, "count"), world.log().as_str()), (100_000, ""));
    for text in ["grow", "made_up = 5", "WEIGHTS.a = 9", "hoi4.get = nil", "string.format = nil", "Unit.x = 1"] {
        effect(&vm, text);
        assert!(world.log().contains("would be forgotten in a save"), "{text}");
    }
    assert!(trigger(&vm, "sum") && trigger(&vm, "class"), "{}", world.log());
}

#[test]
fn order_and_chance_are_the_same_everywhere() {
    let (world, vm) = World::new(&[(
        "a.lua",
        "function order() local t, s = { [3]='c', x=1, [1]='a', [true]=0, b=2, [2.5]='z' }, ''
           for k in pairs(t) do s = s .. tostring(k) .. ' ' end return s == '1 2.5 3 b x true ' end
         function sorted() local t = {}
           for i = 1, 200 do t[i] = { i % 7, i } end
           table.sort(t, function(a, b) return a[1] < b[1] end)
           for i = 2, 200 do
             if t[i-1][1] > t[i][1] or (t[i-1][1] == t[i][1] and t[i-1][2] > t[i][2]) then return false end
           end return true end
         function dice() for i = 1, 50 do local r = hoi4.random(6)
             if r < 1 or r > 6 or r ~= math.floor(r) then error('out of range') end end
           hoi4.set('r', hoi4.random(6)) end",
    )]);
    assert!(trigger(&vm, "order") && trigger(&vm, "sorted"), "{}", world.log());
    effect(&vm, "dice");
    assert_eq!(world.log(), "");
    assert!((1..=6).contains(&(world.get(GERMANY, "r") / 100_000)));
    assert!(!trigger(&vm, "local t = { [{}] = 1 } for k in pairs(t) do end return true"));
    assert!(world.log().contains("no order that is the same everywhere"));
}

fn lines(vm: &Vm, text: &str) -> String {
    vm.effect_text(GERMANY, text, 7, &|| "script".into(), 0)
}

fn line(vm: &Vm, text: &str, not: bool) -> String {
    vm.trigger_text(GERMANY, text, 7, &|| "script".into(), not)
}

#[test]
fn a_tooltip_tells_what_would_happen_and_changes_nothing() {
    let (world, vm) = World::new(&[(
        "a.lua",
        "function reward()
           hoi4.set('visits', hoi4.get('visits') + 1)
           hoi4.effect.add_political_power(hoi4.get('visits') * 10)
           hoi4.each('owned_state', function()
             local works = hoi4.get('factories')
             if works > 5 then hoi4.effect.add_works(works) end
           end)
           print('done')
           hoi4.effect.add_stability(0.1)
         end
         function luck()
           hoi4.effect.add_stability(0.1)
           if hoi4.random(2) == 1 then hoi4.effect.add_war_support(1) end
         end
         function named()
           hoi4.tooltip('council_opens')
           hoi4.effect.add_stability(0.1)
         end",
    )]);
    world.set(GERMANY, "visits", 2);
    let all = "add_political_power = 30\n64:\n  add_works = 8\n65:\n  add_works = 20\nadd_stability = 0.1\n";
    for _ in 0..2 {
        assert_eq!(lines(&vm, "reward"), all);
    }
    assert_eq!(lines(&vm, "luck"), "add_stability = 0.1\n");
    assert_eq!(lines(&vm, "named"), "custom_effect_tooltip = council_opens\n");
    assert_eq!(world.get(GERMANY, "visits"), 200_000);
    assert_eq!(world.log(), "");
    assert!(world.ran.borrow().iter().all(|(_, text)| text.starts_with("every_owned_state")));
    effect(&vm, "reward");
    assert_eq!(world.get(GERMANY, "visits"), 300_000);
    assert_eq!(world.log(), "done");
    effect(&vm, "named");
    assert_eq!(world.log(), "");
}

#[test]
fn a_condition_shows_its_line_only_when_the_line_is_the_whole_truth() {
    let (world, vm) = World::new(&[]);
    let war = "hoi4.trigger.has_country_flag('war')";
    for _ in 0..2 {
        assert_eq!(line(&vm, war, false), "has_country_flag = war");
        assert_eq!(line(&vm, war, true), "not has_country_flag = war");
        assert_eq!(line(&vm, &format!("not {war}"), false), "not has_country_flag = war");
        assert_eq!(line(&vm, &format!("not {war}"), true), "has_country_flag = war");
        assert_eq!(line(&vm, &format!("{war} or hoi4.get('gold') > 5"), false), if world.get(GERMANY, "flag war") > 0 { "has_country_flag = war" } else { "" });
        assert_eq!(line(&vm, "hoi4.get('gold') > 5", false), "");
        world.set(GERMANY, "flag war", 1);
    }
    let own = "hoi4.tooltip('rich') return hoi4.get('gold') > 5";
    assert_eq!(line(&vm, own, false), "custom_trigger_tooltip = { tooltip = rich always = yes }");
    assert!(!trigger(&vm, own));
    assert_eq!(world.log(), "");
}

#[test]
fn a_missing_variable_can_have_a_default() {
    let (world, vm) = World::new(&[]);
    assert!(trigger(&vm, "hoi4.get('gold', 7) == 7 and hoi4.get('gold') == 0 and not hoi4.has('gold')"));
    world.set(GERMANY, "gold", 0);
    assert!(trigger(&vm, "hoi4.get('gold', 7) == 0 and hoi4.has('gold')"));
    assert_eq!(world.log(), "");
}

#[test]
fn a_tooltip_never_says_what_it_cannot_know() {
    let (world, vm) = World::new(&[(
        "a.lua",
        "function rich() hoi4.tooltip('rich_tt') return true end
         function nested()
           if hoi4.trigger('rich_trigger = yes') then hoi4.effect.add_stability(0.1) end
         end
         function own()
           hoi4.set('q', 1)
           if hoi4.has('q') then hoi4.effect.add_stability(hoi4.get('q', 5)) end
           hoi4.set('q', 'THIS')
           if hoi4.has('q') then hoi4.effect.add_stability(2) end
           hoi4.effect.add_stability(hoi4.get('q'))
         end
         function somewhere()
           hoi4.effect.add_stability(1)
           hoi4.scope('random_owned_state', function() hoi4.effect.add_works(1) end)
           hoi4.effect.add_stability(3)
         end
         function war_somewhere()
           local war = hoi4.trigger.has_country_flag('war')
           hoi4.each('nothing', function() end)
           return not war
         end",
    )]);
    world.set(GERMANY, "flag war", 1);
    assert_eq!(lines(&vm, "nested"), "add_stability = 0.1\n");
    assert_eq!(lines(&vm, "own"), "add_stability = 1\nadd_stability = 2\n");
    assert_eq!(lines(&vm, "somewhere"), "add_stability = 1\n");
    assert_eq!(line(&vm, "war_somewhere", false), "");
    assert!(world.ran.borrow().is_empty());
    assert_eq!(world.log(), "");
}
