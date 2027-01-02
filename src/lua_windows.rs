//! Named window handles. Only names and ordinary values cross a call boundary.
use super::{STEPS, State, Vm, allow, answer, reason};
use mlua::{Function, Lua, Table, Value};
use std::rc::Rc;

#[path = "lua_windows_game.rs"]
pub mod game;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Target {
    pub window: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Open,
    Exists,
    Text(String),
    Picture(String, i32),
    Frame(i32),
    Visible(bool),
    Enabled(bool),
    Position,
    Place([i32; 2]),
    Move([i32; 2], f64),
    Point(f64),
    Size,
    Resize([i32; 2]),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reply {
    No,
    Yes,
    Pair([i32; 2]),
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct Keys {
    ctrl: bool,
    shift: bool,
    alt: bool,
    key: u16,
}

fn chord(name: &str) -> Option<Keys> {
    let mut keys = Keys::default();
    for part in name.to_ascii_uppercase().split('+') {
        match part {
            "CTRL" if !keys.ctrl => keys.ctrl = true,
            "SHIFT" if !keys.shift => keys.shift = true,
            "ALT" if !keys.alt => keys.alt = true,
            _ if keys.key == 0 => {
                keys.key = match part {
                    "SPACE" => 32,
                    "ENTER" => 13,
                    "ESC" => 27,
                    "TAB" => 9,
                    "PAGEUP" => 33,
                    "PAGEDOWN" => 34,
                    "END" => 35,
                    "HOME" => 36,
                    "LEFT" => 37,
                    "UP" => 38,
                    "RIGHT" => 39,
                    "DOWN" => 40,
                    s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => {
                        s.as_bytes()[0] as u16
                    }
                    s => {
                        111 + s
                            .strip_prefix('F')?
                            .parse::<u16>()
                            .ok()
                            .filter(|n| (1..=24).contains(n))?
                    }
                }
            }
            _ => return None,
        }
    }
    (keys.key != 0).then_some(keys)
}

#[derive(Clone)]
pub(super) struct Handler {
    target: Target,
    event: String,
    replace: bool,
    source: String,
    keys: Option<Keys>,
    pub(super) callback: Function,
    run: Function,
}

pub(super) fn conflicts(state: &State) {
    let mut seen = std::collections::HashMap::new();
    for h in state.handlers.borrow().iter() {
        if let Some(old) = seen.insert((&h.target, &h.event), &h.source)
            && h.replace
        {
            state.game.log(&format!(
                "handler {} replaces {} for {}.{} {}",
                h.source.replace(".lua:", ".lua#"),
                old.replace(".lua:", ".lua#"),
                h.target.window,
                h.target.name,
                h.event
            ));
        }
    }
}

fn action(op: &str, a: Value, b: Value, seconds: Option<f64>) -> Result<Action, String> {
    let int = |v| {
        match v {
            Value::Integer(n) => i32::try_from(n).ok(),
            Value::Number(n) if n.fract() == 0. && n >= i32::MIN as f64 && n <= i32::MAX as f64 => {
                Some(n as i32)
            }
            _ => None,
        }
        .filter(|n| (-32768..=32767).contains(n))
        .ok_or_else(|| format!("{op} needs a small whole number"))
    };
    let text = |v| match v {
        Value::String(s) if s.as_bytes().len() <= 65535 && !s.as_bytes().contains(&0) => {
            Ok(s.to_string_lossy())
        }
        _ => Err(format!("{op} needs text")),
    };
    let flag = |v| {
        if let Value::Boolean(b) = v {
            Ok(b)
        } else {
            Err(format!("{op} needs true or false"))
        }
    };
    Ok(match op {
        "exists" => Action::Exists,
        "is_open" => Action::Open,
        "position" => Action::Position,
        "size" => Action::Size,
        "set_text" => Action::Text(text(a)?),
        "set_visible" => Action::Visible(flag(a)?),
        "set_enabled" => Action::Enabled(flag(a)?),
        "set_picture" => Action::Picture(text(a)?, if b.is_nil() { 1 } else { int(b)? }),
        "set_frame" => Action::Frame(int(a)?),
        "set_position" => Action::Place([int(a)?, int(b)?]),
        "set_size" => Action::Resize([int(a)?, int(b)?]),
        "point" => Action::Point(
            seconds
                .filter(|s| std::time::Duration::try_from_secs_f64(*s).is_ok_and(|d| !d.is_zero()))
                .ok_or("point needs positive seconds")?,
        ),
        "move" => Action::Move(
            [int(a)?, int(b)?],
            seconds
                .filter(|s| s.is_finite() && *s >= 0.)
                .ok_or("move needs non-negative seconds")?,
        ),
        _ => return Err("unknown widget operation".into()),
    })
}

pub(super) fn bind(lua: &Lua, state: &Rc<State>, raw: &Table) -> mlua::Result<()> {
    let s = state.clone();
    type Registration = (
        String,
        String,
        String,
        Function,
        bool,
        String,
        i32,
        Function,
    );
    raw.set(
        "register",
        lua.create_function(
            move |_, (window, name, event, callback, replace, file, line, run): Registration| {
                Ok(answer((|| {
                    if !s.frames.borrow().is_empty() {
                        return Err("register handlers only while reading the file".into());
                    }
                    let keys = if event == "hotkey" {
                        Some(chord(&name).ok_or("invalid hotkey")?)
                    } else {
                        None
                    };
                    if (window.is_empty() && keys.is_none()) || (name.is_empty() && event != "open")
                    {
                        return Err("missing window or element name".into());
                    }
                    s.handlers.borrow_mut().push(Handler {
                        target: Target { window, name },
                        event,
                        keys,
                        replace,
                        source: format!("{file}:{line}"),
                        callback,
                        run,
                    });
                    Ok(true)
                })()))
            },
        )?,
    )?;
    let s = state.clone();
    type Request = (String, String, String, Value, Value, Option<f64>);
    raw.set(
        "widget",
        lua.create_function(move |_, (window, name, op, a, b, seconds): Request| {
            let result: Result<Reply, String> = (|| {
                let (_, trigger) = s.now()?;
                let act = action(&op, a, b, seconds)?;
                if !matches!(
                    act,
                    Action::Exists | Action::Open | Action::Position | Action::Size
                ) {
                    if trigger {
                        return Err("a trigger may only look".into());
                    }
                    if s.telling() {
                        return Ok(Reply::No);
                    }
                }
                Ok(s.game.widget(&Target { window, name }, act))
            })();
            Ok(match result {
                Ok(Reply::Pair([x, y])) => (Value::Integer(x.into()), Some(y), None),
                Ok(reply) => (Value::Boolean(reply == Reply::Yes), None, None),
                Err(why) => (Value::Boolean(false), None, Some(why)),
            })
        })?,
    )?;
    Ok(())
}

impl Vm {
    // A replacement is committed only after all selected handlers finish successfully.
    fn dispatch(&self, scope: usize, target: &Target, event: &str, keys: Keys, wheel: i32) -> bool {
        if self.busy() {
            return false;
        }
        let handlers = self.state.handlers.borrow();
        let matches = |h: &&Handler| h.target == *target && h.event == event;
        let start = handlers.iter().rposition(|h| matches(&h) && h.replace);
        let mut replace = start.is_some();
        let first = start.unwrap_or(0);
        for (index, h) in handlers
            .iter()
            .enumerate()
            .skip(first)
            .chain(handlers.iter().enumerate().take(first))
        {
            if (index < first && replace) || !matches(&h) {
                continue;
            }
            let result = allow(&self.lua, &self.state, STEPS).and_then(|_| {
                self.within(scope, false, || {
                    h.run.call::<()>((
                        target.window.as_str(),
                        target.name.as_str(),
                        event,
                        keys.shift,
                        keys.ctrl,
                        wheel,
                    ))
                })
            });
            self.state.map.take();
            self.state.left.set(STEPS);
            let restored = self.put_back.call::<()>(());
            if let Err(error) = result.and(restored) {
                let why = reason(&error);
                self.state.game.log(&if why.starts_with("common/lua/") {
                    why
                } else {
                    format!("{}: {why}", h.source)
                });
                replace = false;
            }
        }
        replace
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lua::{Game, Source};
    use std::cell::{Cell, RefCell};
    #[derive(Default)]
    struct Fake {
        live: Cell<bool>,
        writes: RefCell<Vec<(String, i64)>>,
        logs: RefCell<Vec<String>>,
        actions: RefCell<Vec<Action>>,
    }
    impl Game for Rc<Fake> {
        fn widget(&self, t: &Target, a: Action) -> Reply {
            if !self.live.get()
                || !(t.window == "panel" && (t.name == "pay" || a == Action::Open)
                    || t.window == "countrypoliticsview"
                        && matches!(t.name.as_str(), "my_button" | "my_debt"))
            {
                return Reply::No;
            }
            self.actions.borrow_mut().push(a.clone());
            match a {
                Action::Position => Reply::Pair([10, 20]),
                Action::Size => Reply::Pair([32, 24]),
                _ => Reply::Yes,
            }
        }
        fn read(&self, _: usize, _: &str) -> Result<i64, String> {
            Ok(0)
        }
        fn write(&self, scope: usize, n: &str, v: i64) -> Result<(), String> {
            assert_eq!(scope, 7);
            self.writes.borrow_mut().push((n.to_owned(), v));
            Ok(())
        }
        fn run(&self, _: usize, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn check(&self, _: usize, _: &str) -> Result<bool, String> {
            Ok(true)
        }
        fn describe(&self, _: usize, _: &str, _: Option<bool>, _: i32) -> Result<String, String> {
            Ok(String::new())
        }
        fn log(&self, s: &str) {
            self.logs.borrow_mut().push(s.into())
        }
    }
    fn load(fake: &Rc<Fake>, texts: &[&str]) -> Vm {
        let files: Vec<_> = texts
            .iter()
            .enumerate()
            .map(|(i, s)| Source {
                name: format!("common/lua/{i}.lua"),
                text: s.to_string(),
            })
            .collect();
        let (vm, errors) = Vm::new(Box::new(fake.clone()), &files).unwrap();
        assert!(errors.is_empty(), "{errors:?}");
        vm
    }
    fn pay(vm: &Vm) -> bool {
        vm.dispatch(
            7,
            &Target {
                window: "panel".into(),
                name: "pay".into(),
            },
            "click",
            chord("ctrl+shift+m").unwrap(),
            0,
        )
    }
    const FIRST: &str = r#"hoi4.element("panel","pay"):on("click",function(ui)
        assert(ui.ctrl and ui.shift and ui.event=="click" and ui.window=="panel" and ui.name=="pay")
        hoi4.set("first",1)
    end)"#;
    const SECOND: &str =
        r#"hoi4.element("panel","pay"):on("click",function() hoi4.set("second",2) end)"#;
    #[test]
    fn file_order_replacement_failure_budget_and_reload() {
        let f = Rc::new(Fake::default());
        let vm = load(&f, &[FIRST, SECOND]);
        assert!(!pay(&vm));
        assert_eq!(
            *f.writes.take(),
            [("first".into(), 100000), ("second".into(), 200000)]
        );
        let replacement = r#"hoi4.element("panel","pay"):on("click",function() hoi4.set("winner",3) end,{replace=true})"#;
        let vm = load(&f, &[FIRST, replacement]);
        assert!(pay(&vm));
        assert_eq!(f.writes.take(), [("winner".into(), 300000)]);
        assert!(f.logs.take().iter().any(|s| s.contains("replaces")));
        for body in ["assert(false,'broken')", "while true do end"] {
            let failed = format!(
                "hoi4.element('panel','pay'):on('click',function()\n{body}\nend,{{replace=true}})"
            );
            let vm = load(&f, &[FIRST, &failed, SECOND]);
            assert!(!pay(&vm));
            let logs = f.logs.take();
            assert!(
                logs.iter().any(|s| s.starts_with("common/lua/1.lua:2:")),
                "{logs:?}"
            );
            assert_eq!(f.writes.take().len(), 2);
        }
        let vm = load(&f, &[SECOND]);
        assert!(!pay(&vm));
        assert_eq!(f.writes.take(), [("second".into(), 200000)]);
    }
    #[test]
    fn named_handle_rechecks_each_use_and_trigger_cannot_write() {
        let f = Rc::new(Fake::default());
        let vm = load(
            &f,
            &[r#"local b=hoi4.element("panel","pay")
            b:on("click",function(ui)
                if not b:exists() then return end
                local x,y=ui.element:position()
                local w,h=b:size()
                assert(hoi4.is_open("panel") and b:set_position(x,y) and b:set_size(w,h))
                assert(b:set_text("KEY") and b:set_visible(true) and b:set_enabled(false))
                assert(b:set_picture("GFX_test") and b:set_frame(2) and b:move(3,4,0.5))
            end)"#],
        );
        for live in [true, false, true] {
            f.live.set(live);
            assert!(!pay(&vm));
            assert!(f.logs.borrow().is_empty(), "{:?}", f.logs);
            assert_eq!(f.actions.take().len(), if live { 12 } else { 0 });
        }
        assert!(
            !vm.trigger(7, "hoi4.element('panel','pay'):set_text('no')", 5, &|| {
                "probe".into()
            })
        );
        assert!(f.actions.take().is_empty());
        assert!(
            f.logs
                .take()
                .iter()
                .any(|s| s.contains("trigger may only look"))
        );
    }
    #[test]
    fn point_queues_seconds_once_and_refuses_bad_durations_and_triggers() {
        let f = Rc::new(Fake::default());
        let vm = load(
            &f,
            &[r#"local b=hoi4.element("panel","pay")
            b:on("click",function() assert(b:point(0.375)) end)"#],
        );
        f.live.set(true);
        assert!(!pay(&vm));
        assert_eq!(f.actions.take(), [Action::Point(0.375)]);
        for seconds in [
            None,
            Some(0.),
            Some(-1.),
            Some(f64::NAN),
            Some(f64::INFINITY),
        ] {
            assert!(action("point", Value::Nil, Value::Nil, seconds).is_err());
        }
        assert!(
            !vm.trigger(7, "hoi4.element('panel','pay'):point(1)", 5, &|| "probe"
                .into())
        );
        assert!(f.actions.take().is_empty());
    }
    #[test]
    fn window_hotkey_passes_replacement_and_modifiers() {
        let f = Rc::new(Fake::default());
        let vm = load(
            &f,
            &[r#"hoi4.hotkey("ctrl+shift+m", function(ui)
            assert(ui.ctrl and ui.shift and ui.window == "panel")
            hoi4.set("key", 1)
        end, {window="panel", replace=true})"#],
        );
        let target = Target {
            window: "panel".into(),
            name: "ctrl+shift+m".into(),
        };
        assert!(vm.dispatch(7, &target, "hotkey", chord(&target.name).unwrap(), 0));
        assert_eq!(f.writes.take(), [("key".into(), 100000)]);
    }
    #[test]
    fn politics_example_opens_clicks_and_reads_the_wheel() {
        let f = Rc::new(Fake::default());
        f.live.set(true);
        let vm = load(
            &f,
            &[include_str!(
                "../examples/lua_windows/hse_lua_windows/common/lua/politics.lua"
            )],
        );
        let mut t = Target {
            window: "countrypoliticsview".into(),
            name: String::new(),
        };
        vm.dispatch(7, &t, "open", Keys::default(), 0);
        t.name = "my_button".into();
        vm.dispatch(7, &t, "click", Keys::default(), 0);
        vm.dispatch(7, &t, "hover", Keys::default(), 0);
        vm.dispatch(7, &t, "wheel", Keys::default(), -1);
        t.name = "ctrl+shift+m".into();
        vm.dispatch(7, &t, "hotkey", chord(&t.name).unwrap(), 0);
        assert!(f.logs.borrow().is_empty(), "{:?}", f.logs);
        assert!(
            f.actions
                .borrow()
                .contains(&Action::Picture("GFX_my_button_used".into(), 1))
        );
        assert!(f.writes.borrow().contains(&("my_hover".into(), 100000)));
        assert!(f.writes.borrow().contains(&("my_wheel".into(), -100000)));
    }
    #[test]
    fn registration_is_top_level_and_atomic() {
        let f = Rc::new(Fake::default());
        let failed = Source {
            name: "common/lua/bad.lua".into(),
            text: format!(
                "{FIRST}\nlocal function nested() hoi4.hotkey('m',function() end) end\nnested()"
            ),
        };
        let (vm, errors) = Vm::new(Box::new(f), &[failed]).unwrap();
        assert!(
            errors.iter().any(|s| s.contains("top of a common/lua")),
            "{errors:?}"
        );
        assert!(vm.state.handlers.borrow().is_empty());
        assert_eq!(["left", "Right", "pagedown"].map(|k| chord(k).unwrap().key), [37, 39, 34]);
        assert!(chord("ctrl+ctrl+m").is_none());
        assert!(chord("alt+F25").is_none());
    }
}
