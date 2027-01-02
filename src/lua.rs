//! Lua inside ordinary script: `lua = "..."` in effects and triggers, longer code in `common/lua`.
//!
//! This file is the language and its limits. It knows nothing about the game's memory: `lua_game.rs`
//! gives it a [`Game`], a test gives it a made-up one.

// A Lua error jumps back through Rust's frames. With `panic = "abort"` that ends the whole game.
#[cfg(panic = "abort")]
compile_error!("the feature `lua` needs CARGO_PROFILE_RELEASE_PANIC=unwind (or CARGO_PROFILE_DEV_PANIC=unwind)");

use mlua::{Function, HookTriggers, Lua, LuaOptions, StdLib, Table, Value, VmState};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

#[path = "lua_map.rs"]
pub mod map;
#[path = "lua_windows.rs"]
pub mod windows;

/// What a script asks of the game. `scope` is the game's own scope object. Numbers are the game's
/// own: 100000 is one.
pub trait Game {
    fn widget(&self, _target: &windows::Target, _action: windows::Action) -> windows::Reply { windows::Reply::No }
    fn read(&self, scope: usize, name: &str) -> Result<i64, String>;
    fn write(&self, scope: usize, name: &str, value: i64) -> Result<(), String>;
    fn run(&self, scope: usize, text: &str) -> Result<(), String>;
    fn check(&self, scope: usize, text: &str) -> Result<bool, String>;
    /// What the game itself writes into a tooltip for this text. Nothing is carried out.
    fn describe(&self, scope: usize, text: &str, as_trigger: Option<Not>, indent: i32) -> Result<String, String>;
    fn log(&self, text: &str);
    fn map(&self) -> Option<map::Graph> { None }
    fn distance(&self, _a: usize, _b: usize) -> Option<f64> { None }
}

/// Whether the game asks for the text of a trigger inside `NOT`.
pub type Not = bool;

/// One file of `common/lua`, with its name for messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub name: String,
    pub text: String,
}

/// Inside a text that the bridge itself hands to the game: call the waiting function in this scope.
const CALL: &str = "@call";
/// The same for a tooltip: the lines that belong under the name of this scope.
const LINES: &str = "@lines";
const UNDER_THE_NAME: &str = "THIS = { log = \"lua: @lines\" }";
/// Of Lua's own steps, for one call from the game with everything it starts. Never a time: a slow
/// and a fast computer must stop at the same step.
const STEPS: i64 = 1_000_000;
const STEPS_FOR_FILES: i64 = 10_000_000;
const STRIDE: u32 = 1000;
/// What a request to the game counts, so that a loop over them ends too.
const REQUEST: i64 = 100;
const MEMORY: usize = 64 << 20;
const DEPTH: usize = 16;
const MOST_TEXTS: usize = 20_000;

struct Frame {
    scope: usize,
    trigger: bool,
    /// Two scopes of one loop can have the same address. This number they never share.
    id: u64,
}

/// A tooltip in the making. The script runs as always, but what it wants to change is only written down.
#[derive(Default)]
struct Tooltip {
    lines: String,
    /// Named with `hoi4.tooltip`: then the lines of the game stay away.
    own: String,
    /// What the script has set so far, so that it reads its own numbers.
    set: HashMap<(u64, String), i64>,
    /// Set to a name such as `FROM.x`: that there is a value is certain, but not which.
    named: HashSet<(u64, String)>,
    /// The conditions it asked, with their answers, and whether it looked at anything else.
    asked: Vec<(String, bool)>,
    looked: bool,
    /// It came to a random number: nobody can say what follows.
    open: bool,
    indent: i32,
    depth: usize,
}

struct Waiting {
    act: Function,
    error: RefCell<Option<mlua::Error>>,
    stop: Cell<bool>,
}

struct State {
    handlers: RefCell<Vec<windows::Handler>>,
    game: Box<dyn Game>,
    frames: RefCell<Vec<Frame>>,
    waiting: RefCell<Vec<Rc<Waiting>>>,
    tooltip: RefCell<Option<Tooltip>>,
    under: RefCell<String>,
    next: Cell<u64>,
    left: Cell<i64>,
    map: RefCell<Option<Rc<map::Graph>>>,
}

impl State {
    fn now(&self) -> Result<(usize, bool), String> {
        self.left.set(self.left.get() - REQUEST);
        let frames = self.frames.borrow();
        let frame = frames.last().ok_or("the game can only be asked during a call, not while the file is read")?;
        Ok((frame.scope, frame.trigger))
    }

    fn change(&self) -> Result<usize, String> {
        match self.now()? {
            (scope, false) => Ok(scope),
            _ => Err("a trigger may only look".into()),
        }
    }

    fn telling(&self) -> bool {
        self.tooltip.borrow().is_some()
    }

    /// A variable of the whole game is the same one in every scope.
    fn key(&self, name: &str) -> (u64, String) {
        let everywhere = name.starts_with("global.");
        let id = if everywhere { 0 } else { self.frames.borrow().last().map_or(0, |frame| frame.id) };
        (id, name.to_owned())
    }

    fn read(&self, scope: usize, name: &str) -> Result<i64, String> {
        let key = self.key(name);
        if let Some(tooltip) = self.tooltip.borrow_mut().as_mut() {
            tooltip.looked = true;
            if let Some(value) = tooltip.set.get(&key) {
                return Ok(*value);
            }
            if tooltip.named.contains(&key) {
                tooltip.open = true;
                return Err("a tooltip cannot know this value yet".into());
            }
        }
        self.game.read(scope, name)
    }

    fn write(&self, scope: usize, name: &str, value: i64) -> Result<(), String> {
        let key = self.key(name);
        if let Some(tooltip) = self.tooltip.borrow_mut().as_mut() {
            tooltip.named.remove(&key);
            tooltip.set.insert(key, value);
            return Ok(());
        }
        self.game.write(scope, name, value)
    }

    /// `hoi4.set` with a name as the value.
    fn point(&self, scope: usize, name: &str, value: &str) -> Result<(), String> {
        let key = self.key(name);
        if let Some(tooltip) = self.tooltip.borrow_mut().as_mut() {
            tooltip.set.remove(&key);
            tooltip.named.insert(key);
            return Ok(());
        }
        self.game.run(scope, &format!("set_variable = {{ {name} = {value} }}"))
    }

    fn has(&self, scope: usize, name: &str) -> Result<bool, String> {
        let key = self.key(name);
        if let Some(tooltip) = self.tooltip.borrow_mut().as_mut() {
            tooltip.looked = true;
            if tooltip.set.contains_key(&key) || tooltip.named.contains(&key) {
                return Ok(true);
            }
        }
        self.game.check(scope, &format!("has_variable = {name}"))
    }

    fn run(&self, scope: usize, text: &str) -> Result<(), String> {
        let indent = match self.tooltip.borrow().as_ref() {
            Some(tooltip) if tooltip.open => return Ok(()),
            Some(tooltip) => tooltip.indent,
            None => return self.game.run(scope, text),
        };
        let lines = self.game.describe(scope, text, None, indent)?;
        if let Some(tooltip) = self.tooltip.borrow_mut().as_mut() {
            add(&mut tooltip.lines, &lines);
        }
        Ok(())
    }

    fn check(&self, scope: usize, text: &str) -> Result<bool, String> {
        let answer = self.game.check(scope, text)?;
        let depth = self.frames.borrow().len();
        if let Some(tooltip) = self.tooltip.borrow_mut().as_mut() {
            tooltip.looked |= depth != tooltip.depth;
            tooltip.asked.push((text.to_owned(), answer));
        }
        Ok(answer)
    }

    /// `hoi4.tooltip`: outside of a tooltip it does nothing.
    fn name(&self, key: &str) -> Result<(), String> {
        let (scope, trigger) = self.now()?;
        let indent = match self.tooltip.borrow().as_ref() {
            Some(tooltip) => tooltip.indent,
            None => return Ok(()),
        };
        // The text of a trigger waits: only the caller knows whether it stands inside `NOT`.
        let lines = if trigger {
            key.to_owned()
        } else {
            self.game.describe(scope, &format!("custom_effect_tooltip = {key}"), None, indent)?
        };
        if let Some(tooltip) = self.tooltip.borrow_mut().as_mut() {
            add(&mut tooltip.own, &lines);
        }
        Ok(())
    }
}

fn add(text: &mut String, lines: &str) {
    let lines = lines.trim_end_matches('\n');
    if !lines.is_empty() {
        text.push_str(lines);
        text.push('\n');
    }
}

pub struct Vm {
    lua: Lua,
    globals: Table,
    put_back: Function,
    state: Rc<State>,
    texts: RefCell<HashMap<String, HashMap<u64, Function>>>,
    count: Cell<usize>,
}

impl Vm {
    /// Reads all files in order. A file with an error is left out, the reasons come back as text.
    pub fn new(game: Box<dyn Game>, files: &[Source]) -> Result<(Self, Vec<String>), String> {
        // The prelude needs `debug`, no script ever sees it. Nothing here loads a library.
        let libraries = StdLib::TABLE | StdLib::STRING | StdLib::UTF8 | StdLib::MATH | StdLib::DEBUG;
        let lua = unsafe { Lua::unsafe_new_with(libraries, LuaOptions::new()) };
        let state = Rc::new(State {
            handlers: RefCell::default(),
            game,
            frames: RefCell::default(),
            waiting: RefCell::default(),
            tooltip: RefCell::default(),
            under: RefCell::default(),
            next: Cell::new(1),
            left: Cell::new(STEPS_FOR_FILES),
            map: Default::default(),
        });
        let build = || -> mlua::Result<(Self, Vec<String>)> {
            lua.set_memory_limit(MEMORY)?;
            let prelude = lua.load(include_str!("lua_prelude.lua")).set_name("=hoi4").into_function()?;
            let (globals, settle, put_back): (Table, Function, Function) = prelude.call(requests(&lua, &state)?)?;
            let mut wrong = Vec::new();
            let mut names: HashMap<String, String> = HashMap::new();
            for file in files {
                let first = state.handlers.borrow().len();
                let before = names_of(&globals)?;
                let read = || {
                    let chunk = lua.load(&file.text).set_name(format!("@{}", file.name));
                    chunk.set_mode(mlua::chunk::ChunkMode::Text).set_environment(globals.clone()).into_function()?.call::<()>(())
                };
                allow(&lua, &state, STEPS_FOR_FILES)?;
                if let Err(error) = read() {
                    state.handlers.borrow_mut().truncate(first);
                    wrong.push(reason(&error));
                }
                for (name, value) in names_of(&globals)? {
                    match before.get(&name) {
                        Some(old) if *old == value => continue,
                        Some(_) => wrong.push(format!(
                            "{}: '{name}' replaces the one of {}",
                            file.name,
                            names.get(&name).map_or("the extender", String::as_str)
                        )),
                        None => {}
                    }
                    names.insert(name, file.name.clone());
                }
            }
            allow(&lua, &state, STEPS_FOR_FILES)?;
            let callbacks = lua.create_table()?;
            for h in state.handlers.borrow().iter() {
                callbacks.raw_push(h.callback.clone())?;
            }
            settle.call::<()>(callbacks)?;
            windows::conflicts(&state);
            Ok((
                Self {
                    lua: lua.clone(),
                    globals,
                    put_back,
                    state: state.clone(),
                    texts: RefCell::default(),
                    count: Cell::new(0),
                },
                wrong,
            ))
        };
        build().map_err(|error| reason(&error))
    }

    pub fn busy(&self) -> bool {
        !self.state.frames.borrow().is_empty()
    }

    /// Runs the text of an effect. `place` tells equal texts of different files apart, `name` names it.
    pub fn effect(&self, scope: usize, text: &str, place: u64, name: &dyn Fn() -> String) {
        self.start(scope, false, text, place, name);
    }

    /// Answers a trigger. An error is a "no".
    pub fn trigger(&self, scope: usize, text: &str, place: u64, name: &dyn Fn() -> String) -> bool {
        if text == CALL {
            return self.start(scope, true, text, place, name);
        }
        // A condition that a tooltip asks can hold `lua` itself. What that one says is not for this tooltip.
        let around = self.state.tooltip.take();
        let answer = self.start(scope, true, text, place, name);
        self.state.tooltip.replace(around);
        answer
    }

    /// The lines of an effect for a tooltip. The script runs, nothing is changed.
    pub fn effect_text(&self, scope: usize, text: &str, place: u64, name: &dyn Fn() -> String, indent: i32) -> String {
        if text == LINES {
            return self.state.under.borrow().clone();
        }
        let (tooltip, _) = self.tell(scope, false, text, place, name, indent);
        if tooltip.own.is_empty() { tooltip.lines } else { tooltip.own }
    }

    /// The line of a trigger. The game puts its own mark for yes or no in front.
    ///
    /// Without `hoi4.tooltip` there is a line only when the answer hangs on one condition of the game
    /// and nothing else. With several, or with a number, the list would not say what is missing.
    pub fn trigger_text(&self, scope: usize, text: &str, place: u64, name: &dyn Fn() -> String, not: Not) -> String {
        let (tooltip, answer) = self.tell(scope, true, text, place, name, 0);
        let own = tooltip.own.lines().map(|key| (format!("custom_trigger_tooltip = {{ tooltip = {key} always = yes }}"), not));
        let mut asked: Vec<_> = own.collect();
        if asked.is_empty()
            && let ([(text, yes)], false) = (&tooltip.asked[..], tooltip.looked)
        {
            asked.push((text.clone(), not != (*yes != answer)));
        }
        let mut lines = String::new();
        for (text, not) in asked {
            match self.state.game.describe(scope, &text, Some(not), 0) {
                Ok(line) => add(&mut lines, &line),
                Err(why) => self.state.game.log(&format!("{}: {why}", name())),
            }
        }
        lines.trim_end_matches('\n').to_owned()
    }

    fn tell(&self, scope: usize, trigger: bool, text: &str, place: u64, name: &dyn Fn() -> String, indent: i32) -> (Tooltip, bool) {
        let new = Tooltip { indent, depth: self.state.frames.borrow().len() + 1, ..Tooltip::default() };
        // A text can hold `lua` itself. Its tooltip is its own, the one around it goes on after it.
        let around = self.state.tooltip.replace(Some(new));
        let answer = text != CALL && self.start(scope, trigger, text, place, name);
        (self.state.tooltip.replace(around).unwrap_or_default(), answer)
    }

    fn start(&self, scope: usize, trigger: bool, text: &str, place: u64, name: &dyn Fn() -> String) -> bool {
        if text == CALL {
            return self.call_waiting(scope, trigger);
        }
        let depth = self.state.frames.borrow().len();
        if depth == 0 {
            if let Err(error) = allow(&self.lua, &self.state, STEPS) {
                self.state.game.log(&reason(&error));
                return false;
            }
        } else if depth >= DEPTH {
            self.state.game.log(&format!("{}: Lua calls itself too deep through script", name()));
            return false;
        }
        let answer = self.within(scope, trigger, || {
            self.compiled(trigger, text, place, name)?.call::<Value>(())
        });
        if depth == 0 {
            self.state.map.take();
            self.state.left.set(STEPS);
            if let Err(error) = self.put_back.call::<()>(()) {
                self.state.game.log(&reason(&error));
            }
        }
        match answer {
            Ok(value) => !matches!(value, Value::Nil | Value::Boolean(false)),
            Err(error) => {
                if !self.state.tooltip.borrow().as_ref().is_some_and(|tooltip| tooltip.open) {
                    self.state.game.log(&reason(&error));
                }
                false
            }
        }
    }

    fn within<T>(&self, scope: usize, trigger: bool, act: impl FnOnce() -> T) -> T {
        let id = self.state.next.get();
        self.state.next.set(id + 1);
        self.state.frames.borrow_mut().push(Frame { scope, trigger, id });
        let result = act();
        self.state.frames.borrow_mut().pop();
        result
    }

    /// The game has stepped into a scope for `hoi4.scope` or `hoi4.each`.
    fn call_waiting(&self, scope: usize, trigger: bool) -> bool {
        let Some(waiting) = self.state.waiting.borrow().last().cloned() else { return false };
        if waiting.stop.get() {
            return true;
        }
        let before = self.state.tooltip.borrow_mut().as_mut().map(|tooltip| {
            tooltip.indent += 1;
            std::mem::take(&mut tooltip.lines)
        });
        let result = self.within(scope, trigger, || waiting.act.call::<bool>(()));
        if let Some(before) = before {
            self.under_the_name(scope, before);
        }
        match result {
            Ok(stop) => waiting.stop.set(stop),
            Err(error) => {
                waiting.error.replace(Some(error));
                waiting.stop.set(true);
            }
        }
        waiting.stop.get()
    }

    /// What a tooltip collected in a scope goes under the name that the game gives this scope.
    fn under_the_name(&self, scope: usize, before: String) {
        let (inside, indent) = {
            let mut tooltip = self.state.tooltip.borrow_mut();
            let Some(tooltip) = tooltip.as_mut() else { return };
            tooltip.indent -= 1;
            (std::mem::replace(&mut tooltip.lines, before), tooltip.indent)
        };
        if inside.is_empty() {
            return;
        }
        self.state.under.replace(inside);
        let lines = self.state.game.describe(scope, UNDER_THE_NAME, None, indent);
        let inside = self.state.under.take();
        if let Some(tooltip) = self.state.tooltip.borrow_mut().as_mut() {
            add(&mut tooltip.lines, lines.as_ref().unwrap_or(&inside));
        }
    }

    /// A bare name calls that function. In a trigger an expression is its own answer.
    fn compiled(&self, trigger: bool, text: &str, place: u64, name: &dyn Fn() -> String) -> mlua::Result<Function> {
        let place = place << 1 | u64::from(trigger);
        if let Some(found) = self.texts.borrow().get(text).and_then(|places| places.get(&place)) {
            return Ok(found.clone());
        }
        let load = |text: &str| {
            let chunk = self.lua.load(text).set_name(format!("@{}", name()));
            chunk.set_mode(mlua::chunk::ChunkMode::Text).set_environment(self.globals.clone()).into_function()
        };
        let trimmed = text.trim();
        let bare = trimmed.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && trimmed.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.'))
            && !matches!(trimmed, "true" | "false" | "nil" | "return");
        let function = if bare {
            load(&format!("return {trimmed}()"))?
        } else if trigger {
            load(&format!("return {text}")).or_else(|_| load(text))?
        } else {
            load(text)?
        };
        if self.count.get() >= MOST_TEXTS {
            self.texts.borrow_mut().clear();
            self.count.set(0);
        }
        self.count.set(self.count.get() + 1);
        self.texts.borrow_mut().entry(text.to_owned()).or_default().insert(place, function.clone());
        Ok(function)
    }
}

/// A fresh count of steps. Setting the hook again also starts Lua's own count at zero, so that a
/// call always stops at the same step, whatever ran before it.
fn allow(lua: &Lua, state: &Rc<State>, steps: i64) -> mlua::Result<()> {
    state.left.set(steps);
    let state = state.clone();
    lua.set_hook(HookTriggers::new().every_nth_instruction(STRIDE), move |lua, _| {
        state.left.set(state.left.get() - i64::from(STRIDE));
        if state.left.get() > 0 {
            return Ok(VmState::Continue);
        }
        // The step can fall into the prelude. The message names the script that called it.
        let (source, line) = (0..DEPTH)
            .map_while(|level| lua.inspect_stack(level, |at| {
                let source = at.source();
                (source.what != "C" && source.source.as_deref() != Some("=hoi4")).then(|| {
                    let name = source.short_src.map(|name| name.into_owned()).unwrap_or_default();
                    (name, at.current_line().unwrap_or(0))
                })
            }))
            .flatten()
            .next()
            .unwrap_or_default();
        Err(mlua::Error::RuntimeError(format!("{source}:{line}: stopped, too many steps in one call")))
    })
}

/// The address stands for the value: enough to see that a name now means something else.
fn names_of(globals: &Table) -> mlua::Result<HashMap<String, usize>> {
    globals.pairs::<Value, Value>().map(|pair| {
        let (name, value) = pair?;
        Ok((name.to_string()?, value.to_pointer() as usize))
    }).collect()
}

fn answer<T>(result: Result<T, String>) -> (Option<T>, Option<String>) {
    match result {
        Ok(value) => (Some(value), None),
        Err(why) => (None, Some(why)),
    }
}

fn requests(lua: &Lua, state: &Rc<State>) -> mlua::Result<Table> {
    let raw = lua.create_table()?;
    map::bind(lua, state, &raw)?;
    windows::bind(lua, state, &raw)?;
    let s = state.clone();
    raw.set("read", lua.create_function(move |_, name: String| {
        Ok(answer(s.now().and_then(|(scope, _)| s.read(scope, &name))))
    })?)?;
    let s = state.clone();
    raw.set("write", lua.create_function(move |_, (name, value): (String, i64)| {
        Ok(answer(s.change().and_then(|scope| s.write(scope, &name, value)).map(|()| true)))
    })?)?;
    let s = state.clone();
    raw.set("point", lua.create_function(move |_, (name, value): (String, String)| {
        Ok(answer(s.change().and_then(|scope| s.point(scope, &name, &value)).map(|()| true)))
    })?)?;
    let s = state.clone();
    raw.set("has", lua.create_function(move |_, name: String| {
        Ok(answer(s.now().and_then(|(scope, _)| s.has(scope, &name))))
    })?)?;
    let s = state.clone();
    raw.set("run", lua.create_function(move |_, text: String| {
        Ok(answer(s.change().and_then(|scope| s.run(scope, &text)).map(|()| true)))
    })?)?;
    let s = state.clone();
    raw.set("check", lua.create_function(move |_, text: String| {
        Ok(answer(s.now().and_then(|(scope, _)| s.check(scope, &text))))
    })?)?;
    let s = state.clone();
    raw.set("enter", lua.create_function(move |_, (text, act): (String, Function)| {
        let (scope, trigger) = match s.now() {
            Ok(now) => now,
            Err(why) => return Ok((None, Some(why))),
        };
        if let Some(tooltip) = s.tooltip.borrow_mut().as_mut() {
            tooltip.looked = true;
            // Which state or country it will be is as open as a random number.
            if text.starts_with("random_") {
                tooltip.open = true;
                return Ok((None, Some("a tooltip cannot know a random scope".into())));
            }
        }
        let waiting = Rc::new(Waiting { act, error: RefCell::default(), stop: Cell::new(false) });
        if s.waiting.borrow().len() >= DEPTH {
            return Ok((None, Some("too many scopes inside each other".into())));
        }
        s.waiting.borrow_mut().push(waiting.clone());
        let result =
            if trigger { s.game.check(scope, &text).map(drop) } else { s.game.run(scope, &text) };
        s.waiting.borrow_mut().pop();
        match waiting.error.take() {
            Some(error) => Err(error),
            None => Ok(answer(result.map(|()| true))),
        }
    })?)?;
    let s = state.clone();
    raw.set("tooltip", lua.create_function(move |_, key: String| Ok(answer(s.name(&key).map(|()| true))))?)?;
    // Before a random number. A tooltip ends here, with what is certain.
    let s = state.clone();
    raw.set("chance", lua.create_function(move |_, ()| {
        Ok(s.tooltip.borrow_mut().as_mut().is_some_and(|tooltip| {
            tooltip.open = true;
            true
        }))
    })?)?;
    let s = state.clone();
    raw.set("asking", lua.create_function(move |_, ()| {
        Ok(s.frames.borrow().last().is_some_and(|frame| frame.trigger))
    })?)?;
    let s = state.clone();
    raw.set("spent", lua.create_function(move |_, ()| Ok(s.left.get() <= 0))?)?;
    let s = state.clone();
    raw.set("log", lua.create_function(move |_, text: String| {
        s.left.set(s.left.get() - REQUEST);
        // The game draws a tooltip again and again. The line belongs to the real call.
        if !s.telling() {
            s.game.log(&text);
        }
        Ok(())
    })?)?;
    let s = state.clone();
    raw.set("keys", lua.create_function(move |lua, table: Table| keys(lua, &s, table))?)?;
    Ok(raw)
}

/// The keys in an order that does not depend on addresses: numbers, then texts, then no and yes.
fn keys(lua: &Lua, state: &State, table: Table) -> mlua::Result<Table> {
    let mut numbers = Vec::new();
    let mut texts = Vec::new();
    let mut answers = Vec::new();
    for pair in table.pairs::<Value, Value>() {
        let key = pair?.0;
        match &key {
            Value::Integer(number) => numbers.push((*number as f64, key)),
            Value::Number(number) => numbers.push((*number, key)),
            Value::String(text) => texts.push((text.as_bytes().to_vec(), key)),
            Value::Boolean(yes) => answers.push((*yes, key)),
            other => {
                return Err(mlua::Error::RuntimeError(format!(
                    "pairs: a {} as a key has no order that is the same everywhere",
                    other.type_name()
                )));
            }
        }
    }
    state.left.set(state.left.get() - 4 * (numbers.len() + texts.len()) as i64);
    numbers.sort_by(|a, b| a.0.total_cmp(&b.0));
    texts.sort_by(|a, b| a.0.cmp(&b.0));
    answers.sort_by_key(|a| a.0);
    let all = numbers.into_iter().map(|a| a.1).chain(texts.into_iter().map(|a| a.1));
    lua.create_sequence_from(all.chain(answers.into_iter().map(|a| a.1)))
}

/// File, line and reason, without the list of calls below it.
fn reason(error: &mlua::Error) -> String {
    let text = match error {
        mlua::Error::CallbackError { cause, .. } => return reason(cause),
        mlua::Error::RuntimeError(text) | mlua::Error::SyntaxError { message: text, .. } => text.clone(),
        other => other.to_string(),
    };
    text.split("\nstack traceback").next().unwrap_or_default().trim().to_owned()
}
