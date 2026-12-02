//! Cache compiled host Luau per process. Plugin VMs share the same source for
//! modules such as `@opencode/plugin` and the native-call wrappers. [`load`]
//! reuses their bytecode instead of compiling the source for each new VM.
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use mlua::Lua;
use mlua::chunk::{Chunk, ChunkMode, Compiler};

/// Bytecode by the text's address and length: a `'static` text is the same text for the whole run.
static COMPILED: Mutex<BTreeMap<(usize, usize), Arc<[u8]>>> = Mutex::new(BTreeMap::new());

/// `lua.load(source)` for a piece of host Luau that never changes: compiled the first time it is
/// asked for, with the settings Rune compiles a script's modules with (`rune_luau`'s `compiler`),
/// and loaded from that bytecode from then on. Text that doesn't compile loads as text, so its
/// error reads as it always did.
pub fn load(lua: &Lua, source: &'static str) -> Chunk<'static> {
    let key = (source.as_ptr() as usize, source.len());
    let kept = COMPILED.lock().unwrap_or_else(PoisonError::into_inner).get(&key).cloned();
    let bytes = match kept {
        Some(bytes) => bytes,
        None => {
            let compiler = Compiler::new().set_optimization_level(2).set_type_info_level(1).set_debug_level(1);
            let Ok(bytes) = compiler.compile(source) else { return lua.load(source) };
            let bytes: Arc<[u8]> = bytes.into();
            COMPILED.lock().unwrap_or_else(PoisonError::into_inner).insert(key, bytes.clone());
            bytes
        }
    };
    lua.load(bytes.to_vec()).set_mode(ChunkMode::Binary)
}
