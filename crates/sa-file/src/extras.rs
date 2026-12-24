//! Fields a newer minor version added. `sa_model` drops them when it reads, so they are remembered here by project
//! uid and put back when the same project is written. They last as long as the app runs.

use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

#[derive(Default)]
pub struct Extras {
    pub minor: u32,
    pub manifest: Map<String, Value>,
    pub side: Option<Value>,
    pub paras: HashMap<u64, Value>,
    /// Element names we do not know: the paragraph is General here and gets its name back if it is still General.
    pub elements: HashMap<u64, String>,
    /// Whole entries of kinds we do not know.
    pub entries: Vec<(String, Vec<u8>)>,
}

static ALL: LazyLock<Mutex<HashMap<String, Arc<Extras>>>> = LazyLock::new(Default::default);

pub fn remember(uid: &str, e: Option<Extras>) {
    let mut all = ALL.lock().unwrap_or_else(|p| p.into_inner());
    match e {
        Some(e) => all.insert(uid.to_owned(), Arc::new(e)),
        None => all.remove(uid),
    };
}

pub fn of(uid: &str) -> Option<Arc<Extras>> {
    ALL.lock().unwrap_or_else(|p| p.into_inner()).get(uid).cloned()
}

/// What `theirs` has that `ours` lost.
pub fn lost(theirs: &Value, ours: &Value) -> Option<Value> {
    match (theirs, ours) {
        (Value::Object(t), Value::Object(o)) => {
            let out: Map<String, Value> = t
                .iter()
                .filter_map(|(k, v)| match o.get(k) {
                    None => Some((k.clone(), v.clone())),
                    Some(ov) => lost(v, ov).map(|x| (k.clone(), x)),
                })
                .collect();
            (!out.is_empty()).then_some(Value::Object(out))
        }
        (Value::Array(t), Value::Array(o)) if t.len() == o.len() => {
            let out: Vec<Value> = t.iter().zip(o).map(|(a, b)| lost(a, b).unwrap_or(Value::Null)).collect();
            out.iter().any(|v| !v.is_null()).then_some(Value::Array(out))
        }
        _ => None,
    }
}

/// Put them back, never over what we have now.
pub fn put_back(ours: &mut Value, extra: &Value) {
    match (ours, extra) {
        (Value::Object(o), Value::Object(e)) => {
            for (k, v) in e {
                match o.get_mut(k) {
                    Some(mine) => put_back(mine, v),
                    None => {
                        o.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        // items of a list are told apart by place only, so a list that changed length keeps none
        (Value::Array(o), Value::Array(e)) if o.len() == e.len() => {
            for (a, b) in o.iter_mut().zip(e) {
                if !b.is_null() {
                    put_back(a, b);
                }
            }
        }
        _ => {}
    }
}
