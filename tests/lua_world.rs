//! A made-up game for the Lua bridge: variables per scope, a few states, a few effects.
#![allow(dead_code)]

use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use winmm::lua::{Game, Source, Vm};

pub const GERMANY: usize = 1;
const STATES: [(usize, i64); 3] = [(64, 8), (65, 20), (66, 3)];

#[derive(Default)]
pub struct World {
    pub variables: RefCell<BTreeMap<(usize, String), i64>>,
    pub ran: RefCell<Vec<(usize, String)>>,
    pub log: RefCell<Vec<String>>,
    pub map: RefCell<Option<fn() -> winmm::lua::map::Graph>>,
    draws: RefCell<i64>,
    vm: OnceCell<Weak<Vm>>,
}

pub struct Played(Rc<World>);

const UNIT: i64 = 100_000;

impl Game for Played {
    fn map(&self) -> Option<winmm::lua::map::Graph> {
        self.0.map.borrow().map(|make| make())
    }

    fn distance(&self, a: usize, b: usize) -> Option<f64> {
        (a <= 6 && b <= 6).then_some(a.abs_diff(b) as f64 * 2.5)
    }

    fn read(&self, scope: usize, name: &str) -> Result<i64, String> {
        if name == "THIS" {
            return Ok(if scope == GERMANY { 0x4052_4547 } else { scope as i64 | !0x3fff_ffff });
        }
        if name.contains('?') {
            return Err(format!("the game does not understand the variable '{name}'"));
        }
        Ok(self.0.variables.borrow().get(&(scope, name.to_owned())).copied().unwrap_or(0))
    }

    fn write(&self, scope: usize, name: &str, value: i64) -> Result<(), String> {
        self.0.variables.borrow_mut().insert((scope, name.to_owned()), value);
        Ok(())
    }

    fn run(&self, scope: usize, text: &str) -> Result<(), String> {
        if text.starts_with("set_temp_variable_to_random") {
            let mut draws = self.0.draws.borrow_mut();
            *draws = (*draws * 37 + 12_345) % UNIT;
            return self.write(scope, "hse_lua_random", *draws);
        }
        self.0.ran.borrow_mut().push((scope, text.to_owned()));
        if text.starts_with("broken") {
            return Err(format!("the game does not understand: {text}"));
        }
        self.step(text, |vm, state| {
            vm.effect(state, "@call", 0, &String::new);
            false
        });
        Ok(())
    }

    fn check(&self, scope: usize, text: &str) -> Result<bool, String> {
        if let Some(name) = text.strip_prefix("has_variable = ") {
            return Ok(self.0.variables.borrow().contains_key(&(scope, name.to_owned())));
        }
        if let Some(flag) = text.strip_prefix("has_country_flag = ") {
            return Ok(self.0.variables.borrow().contains_key(&(scope, format!("flag {flag}"))));
        }
        if text == "rich_trigger = yes" {
            let vm = self.0.vm.get().and_then(Weak::upgrade).unwrap();
            return Ok(vm.trigger(scope, "rich", 9, &String::new));
        }
        Ok(self.step(text, |vm, state| vm.trigger(state, "@call", 0, &String::new)))
    }

    fn describe(&self, scope: usize, text: &str, as_trigger: Option<bool>, indent: i32) -> Result<String, String> {
        let front = "  ".repeat(indent as usize);
        if text.contains("lua: @lines") {
            let vm = self.0.vm.get().and_then(Weak::upgrade).unwrap();
            return Ok(format!("{front}{scope}:\n{}", vm.effect_text(scope, "@lines", 0, &String::new, indent + 1)));
        }
        let not = if as_trigger == Some(true) { "not " } else { "" };
        Ok(format!("{front}{not}{text}\n"))
    }

    fn log(&self, text: &str) {
        self.0.log.borrow_mut().push(text.to_owned());
    }
}

impl Played {
    fn step(&self, text: &str, call: impl Fn(&Vm, usize) -> bool) -> bool {
        let Some(vm) = self.0.vm.get().and_then(Weak::upgrade) else { return false };
        if !text.contains("log = \"lua: @call\"") {
            return false;
        }
        match text.split(' ').next().unwrap() {
            "every_owned_state" | "any_owned_state" => STATES.iter().any(|&(state, _)| call(&vm, state)),
            "THIS" => call(&vm, GERMANY),
            number => number.parse().is_ok_and(|state| call(&vm, state)),
        }
    }
}

impl World {
    pub fn new(files: &[(&str, &str)]) -> (Rc<Self>, Rc<Vm>) {
        let world = Rc::new(Self::default());
        for (state, factories) in STATES {
            world.set(state, "factories", factories);
        }
        let files: Vec<Source> = files
            .iter()
            .map(|(name, text)| Source { name: format!("common/lua/{name}"), text: (*text).to_owned() })
            .collect();
        let (vm, wrong) = Vm::new(Box::new(Played(world.clone())), &files).unwrap();
        let vm = Rc::new(vm);
        let _ = world.vm.set(Rc::downgrade(&vm));
        world.log.borrow_mut().extend(wrong);
        (world, vm)
    }

    pub fn set(&self, scope: usize, name: &str, value: i64) {
        self.variables.borrow_mut().insert((scope, name.to_owned()), value * UNIT);
    }

    /// In the game's own numbers.
    pub fn get(&self, scope: usize, name: &str) -> i64 {
        self.variables.borrow().get(&(scope, name.to_owned())).copied().unwrap_or(0)
    }

    pub fn log(&self) -> String {
        std::mem::take(&mut *self.log.borrow_mut()).join("\n")
    }
}

pub fn effect(vm: &Vm, text: &str) {
    vm.effect(GERMANY, text, 7, &|| "common/decisions/test.txt line 12".into());
}

pub fn trigger(vm: &Vm, text: &str) -> bool {
    vm.trigger(GERMANY, text, 7, &|| "common/decisions/test.txt line 12".into())
}
