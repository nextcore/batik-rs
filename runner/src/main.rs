use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString};
use std::fs;
use std::os::raw::c_char;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, RwLock};

// Link ke pustaka pre-compiled libbatik_bridge.so & libpakem.so
extern "C" {
    fn batik_bridge_invoke(slot: *const c_char, payload: *const c_char) -> *const c_char;
}

pub fn invoke_pakem(slot: &str, payload: &str) -> String {
    let s = CString::new(slot).unwrap_or_default();
    let p = CString::new(payload).unwrap_or_default();
    unsafe {
        let ptr = batik_bridge_invoke(s.as_ptr(), p.as_ptr());
        if ptr.is_null() {
            "".to_string()
        } else {
            CStr::from_ptr(ptr).to_string_lossy().into_owned()
        }
    }
}

// Export callback yang akan dipanggil balik oleh Axum / HTTP engine di libpakem.so
// Menjaga simbol nama mfl_zeno_callback_0 yang dicari oleh libpakem.so
#[no_mangle]
pub extern "C" fn mfl_zeno_callback_0(hook: *const c_char, payload: *const c_char) -> *const c_char {
    let hook_str = unsafe {
        if hook.is_null() { "" } else { CStr::from_ptr(hook).to_str().unwrap_or("") }
    };
    let payload_str = unsafe {
        if payload.is_null() { "" } else { CStr::from_ptr(payload).to_str().unwrap_or("") }
    };

    let result = ENGINE.dispatch(hook_str, payload_str);
    let c_res = CString::new(result).unwrap_or_default();
    c_res.into_raw()
}

// Global Singleton Engine
static ENGINE: LazyLock<OrchestratorEngine> = LazyLock::new(|| OrchestratorEngine {
    hooks: RwLock::new(HashMap::new()),
    loaded_files: RwLock::new(HashSet::new()),
    top_level_vars: RwLock::new(HashMap::new()),
});

// --- AST Ringkas untuk .btk ---
#[derive(Debug, Clone)]
pub enum Expr {
    Literal(String),
    Var(String),
    Concat(Box<Expr>, Box<Expr>),
    Call { target: String, args: Vec<Expr> },
}

#[derive(Debug, Clone)]
pub enum Condition {
    Eq(Expr, Expr),
    Neq(Expr, Expr),
    Gt(Expr, Expr),
    Lt(Expr, Expr),
    Truthy(Expr),
    And(Box<Condition>, Box<Condition>),
    Or(Box<Condition>, Box<Condition>),
}

#[derive(Debug, Clone)]
pub enum Stmt {
    VarDecl { name: String, expr: Expr },
    Expr(Expr),
    Return(Expr),
    If { cond: Condition, body: Vec<Stmt> },
}

#[derive(Debug, Clone)]
pub struct Hook {
    pub verb_path: String,
    pub param: String,
    pub body: Vec<Stmt>,
}

pub struct OrchestratorEngine {
    pub hooks: RwLock<HashMap<String, Hook>>,
    pub loaded_files: RwLock<HashSet<String>>,
    pub top_level_vars: RwLock<HashMap<String, String>>,
}

impl OrchestratorEngine {
    pub fn load_file(&self, path_str: &str) -> Result<Option<String>, String> {
        let path = PathBuf::from(path_str);
        let canonical = fs::canonicalize(&path)
            .map_err(|e| format!("File not found {}: {}", path_str, e))?;
        let canon_str = canonical.to_string_lossy().to_string();

        {
            let mut loaded = self.loaded_files.write().unwrap();
            if loaded.contains(&canon_str) {
                return Ok(None);
            }
            loaded.insert(canon_str);
        }

        println!("[.btk] loading: {}", path_str);
        let content = fs::read_to_string(&canonical)
            .map_err(|e| format!("Cannot read {}: {}", path_str, e))?;

        let base_dir = path.parent().unwrap_or(Path::new("")).to_path_buf();
        let mut server_addr = None;

        let lines: Vec<String> = content.lines().map(|s| s.to_string()).collect();
        let mut i = 0;

        while i < lines.len() {
            let line = lines[i].trim();
            if line.is_empty() || line.starts_with("//") || line.starts_with("#") {
                i += 1;
                continue;
            }

            if line.starts_with("import ") {
                let sub = line.trim_start_matches("import ").trim().trim_matches('"');
                let sub_path = base_dir.join(sub);
                let sub_str = sub_path.to_string_lossy().to_string();
                if let Ok(Some(addr)) = self.load_file(&sub_str) {
                    if server_addr.is_none() {
                        server_addr = Some(addr);
                    }
                }
                i += 1;
                continue;
            }

            if line.starts_with("serve(") && line.ends_with(")") {
                let addr = line.trim_start_matches("serve(").trim_end_matches(")").trim().trim_matches('"');
                server_addr = Some(addr.to_string());
                i += 1;
                continue;
            }

            if line.starts_with("on ") && line.contains('{') {
                let open_brace = line.find('{').unwrap();
                let decl = line[..open_brace].trim();
                let verb_path = if let Some(q1) = decl.find('"') {
                    if let Some(q2) = decl[q1+1..].find('"') {
                        decl[q1+1..q1+1+q2].to_string()
                    } else { "".to_string() }
                } else { "".to_string() };

                let param = if let Some(p1) = decl.find('(') {
                    if let Some(p2) = decl.find(')') {
                        decl[p1+1..p2].trim().to_string()
                    } else { "".to_string() }
                } else { "".to_string() };

                let mut hook_lines = Vec::new();
                let mut depth = 1;
                i += 1;
                while i < lines.len() && depth > 0 {
                    let h_line = lines[i].trim();
                    let (o, c) = count_braces(h_line);
                    let new_depth = depth + o - c;
                    if new_depth <= 0 {
                        depth = 0;
                    } else {
                        depth = new_depth;
                        if !h_line.is_empty() && !h_line.starts_with("//") {
                            hook_lines.push(h_line.to_string());
                        }
                    }
                    i += 1;
                }

                let body = parse_statements(&hook_lines);
                let hook = Hook { verb_path: verb_path.clone(), param, body };
                self.hooks.write().unwrap().insert(verb_path.clone(), hook);
                println!("  -> hook [{}] registered ({} stmts)", verb_path, hook_lines.len());
                continue;
            }

            // Top-level statements
            let stmt = parse_stmt(line);
            let mut top_vars = self.top_level_vars.write().unwrap();
            self.exec_stmt(&stmt, &mut top_vars, "");
            i += 1;
        }

        Ok(server_addr)
    }

    pub fn dispatch(&self, hook_name: &str, payload: &str) -> String {
        let hook_opt = {
            let hooks = self.hooks.read().unwrap();
            hooks.get(hook_name).cloned()
        };

        if let Some(hook) = hook_opt {
            let mut vars = {
                let top = self.top_level_vars.read().unwrap();
                top.clone()
            };
            if !hook.param.is_empty() {
                vars.insert(hook.param.clone(), payload.to_string());
            }
            vars.insert("$payload".to_string(), payload.to_string());

            for stmt in &hook.body {
                let (val, has_ret) = self.exec_stmt(stmt, &mut vars, payload);
                if has_ret {
                    return val;
                }
            }
            "".to_string()
        } else {
            "".to_string()
        }
    }

    fn exec_stmt(&self, stmt: &Stmt, vars: &mut HashMap<String, String>, payload: &str) -> (String, bool) {
        match stmt {
            Stmt::VarDecl { name, expr } => {
                let val = self.eval_expr(expr, vars, payload);
                vars.insert(name.clone(), val);
                ("".to_string(), false)
            }
            Stmt::Expr(expr) => {
                let _ = self.eval_expr(expr, vars, payload);
                ("".to_string(), false)
            }
            Stmt::Return(expr) => {
                let val = self.eval_expr(expr, vars, payload);
                (val, true)
            }
            Stmt::If { cond, body } => {
                if self.eval_condition(cond, vars, payload) {
                    for s in body {
                        let (val, has_ret) = self.exec_stmt(s, vars, payload);
                        if has_ret {
                            return (val, true);
                        }
                    }
                }
                ("".to_string(), false)
            }
        }
    }

    fn eval_condition(&self, cond: &Condition, vars: &HashMap<String, String>, payload: &str) -> bool {
        match cond {
            Condition::And(a, b) => self.eval_condition(a, vars, payload) && self.eval_condition(b, vars, payload),
            Condition::Or(a, b) => self.eval_condition(a, vars, payload) || self.eval_condition(b, vars, payload),
            Condition::Eq(a, b) => self.eval_expr(a, vars, payload) == self.eval_expr(b, vars, payload),
            Condition::Neq(a, b) => self.eval_expr(a, vars, payload) != self.eval_expr(b, vars, payload),
            Condition::Gt(a, b) => {
                let a_num: i64 = self.eval_expr(a, vars, payload).parse().unwrap_or(0);
                let b_num: i64 = self.eval_expr(b, vars, payload).parse().unwrap_or(0);
                a_num > b_num
            }
            Condition::Lt(a, b) => {
                let a_num: i64 = self.eval_expr(a, vars, payload).parse().unwrap_or(0);
                let b_num: i64 = self.eval_expr(b, vars, payload).parse().unwrap_or(0);
                a_num < b_num
            }
            Condition::Truthy(e) => {
                let val = self.eval_expr(e, vars, payload);
                !val.is_empty() && val != "0" && val != "false"
            }
        }
    }

    fn eval_expr(&self, expr: &Expr, vars: &HashMap<String, String>, payload: &str) -> String {
        match expr {
            Expr::Literal(s) => s.clone(),
            Expr::Var(name) => vars.get(name).cloned().unwrap_or_else(|| name.clone()),
            Expr::Concat(left, right) => {
                let l = self.eval_expr(left, vars, payload);
                let r = self.eval_expr(right, vars, payload);
                format!("{}{}", l, r)
            }
            Expr::Call { target, args } => {
                let mut evaluated_args = Vec::new();
                for a in args {
                    evaluated_args.push(self.eval_expr(a, vars, payload));
                }
                self.invoke_target(target, &evaluated_args, vars, payload)
            }
        }
    }

    // Mendelegasikan fungsi bawaan dan slot ke pre-compiled libpakem.so
    fn invoke_target(&self, target: &str, args: &[String], vars: &HashMap<String, String>, payload: &str) -> String {
        match target {
            "println" | "print" => {
                if let Some(msg) = args.first() {
                    println!("{}", msg);
                }
                "".to_string()
            }
            "str" | "parse_int" => args.first().cloned().unwrap_or_default(),
            "req.input" => {
                let field = args.first().map(|s| s.as_str()).unwrap_or("");
                get_json_field(payload, field)
            }
            "req.all" => payload.to_string(),
            "req.validate" => {
                let rules = args.first().map(|s| s.as_str()).unwrap_or("");
                validate_rules(payload, rules)
            }
            "req.error" => {
                let msg = args.first().map(|s| s.as_str()).unwrap_or("");
                format!("{{\"ok\":false,\"error\":\"{}\"}}", msg)
            }
            "req.ok" => {
                if args.is_empty() {
                    "{\"ok\":true}".to_string()
                } else {
                    format_json_kv(&format!("ok:true|{}", args[0]))
                }
            }
            "response.json" | "res.json" => {
                let spec = args.first().map(|s| s.as_str()).unwrap_or("");
                format_json_kv(spec)
            }
            "json_get" | "json_field" => {
                let json_str = args.get(0).map(|s| s.as_str()).unwrap_or("");
                let key = args.get(1).map(|s| s.as_str()).unwrap_or("");
                get_json_field(json_str, key)
            }
            // Delegasi ORM Facade ke pakem.db.* & pakem.orm.*
            "Model.all" => invoke_pakem("pakem.db.all", args.first().map(|s| s.as_str()).unwrap_or("")),
            "Model.find" => invoke_pakem("pakem.db.find", args.first().map(|s| s.as_str()).unwrap_or("")),
            "Model.with" => invoke_pakem("pakem.orm.with", args.first().map(|s| s.as_str()).unwrap_or("")),
            "Model.create" => {
                let table = args.get(0).map(|s| s.as_str()).unwrap_or("");
                let data = args.get(1).map(|s| s.as_str()).unwrap_or("{}");
                let insert_spec = format!("{{\"table\":\"{}\",\"data\":{}}}", table, data);
                invoke_pakem("pakem.db.create", &insert_spec)
            }
            "Model.delete" => invoke_pakem("pakem.db.delete", args.first().map(|s| s.as_str()).unwrap_or("")),
            // Delegasi Transaksi Finansial ACID ke pakem.tx.*
            "DB.connect" => invoke_pakem("pakem.db.connect", args.first().map(|s| s.as_str()).unwrap_or("")),
            "DB.execute" => invoke_pakem("pakem.db.execute", args.first().map(|s| s.as_str()).unwrap_or("")),
            "DB.begin" => invoke_pakem("pakem.tx.begin", ""),
            "DB.commit" => invoke_pakem("pakem.tx.commit", args.first().map(|s| s.as_str()).unwrap_or("")),
            "DB.rollback" => invoke_pakem("pakem.tx.rollback", args.first().map(|s| s.as_str()).unwrap_or("")),
            "DB.tx_execute" => {
                let tx_id = args.get(0).map(|s| s.as_str()).unwrap_or("");
                let sql = args.get(1).map(|s| s.as_str()).unwrap_or("");
                let spec = format!("{{\"tx_id\":{},\"sql\":\"{}\"}}", tx_id, sql);
                invoke_pakem("pakem.tx.execute", &spec)
            }
            "DB.tx_decrement" => {
                let tx_id = args.get(0).map(|s| s.as_str()).unwrap_or("");
                let spec_str = args.get(1).map(|s| s.as_str()).unwrap_or("");
                let p: Vec<&str> = spec_str.split(':').collect();
                if p.len() >= 5 {
                    let tbl = p[0].trim();
                    let k_col = p[1].trim();
                    let k_val = p[2].trim();
                    let col = p[3].trim();
                    let amt = p[4].trim();
                    let payload = format!(
                        "{{\"tx_id\":{},\"table\":\"{}\",\"key_col\":\"{}\",\"key_val\":\"{}\",\"col\":\"{}\",\"amount\":{}}}",
                        tx_id, tbl, k_col, k_val, col, amt
                    );
                    invoke_pakem("pakem.tx.decrement", &payload)
                } else {
                    "{\"ok\":false,\"error\":\"invalid_mutator_spec\"}".to_string()
                }
            }
            "DB.tx_increment" => {
                let tx_id = args.get(0).map(|s| s.as_str()).unwrap_or("");
                let spec_str = args.get(1).map(|s| s.as_str()).unwrap_or("");
                let p: Vec<&str> = spec_str.split(':').collect();
                if p.len() >= 5 {
                    let tbl = p[0].trim();
                    let k_col = p[1].trim();
                    let k_val = p[2].trim();
                    let col = p[3].trim();
                    let amt = p[4].trim();
                    let payload = format!(
                        "{{\"tx_id\":{},\"table\":\"{}\",\"key_col\":\"{}\",\"key_val\":\"{}\",\"col\":\"{}\",\"amount\":{}}}",
                        tx_id, tbl, k_col, k_val, col, amt
                    );
                    invoke_pakem("pakem.tx.increment", &payload)
                } else {
                    "{\"ok\":false,\"error\":\"invalid_mutator_spec\"}".to_string()
                }
            }
            "DB.savepoint" => {
                let tx_id = args.get(0).map(|s| s.as_str()).unwrap_or("");
                let sp = args.get(1).map(|s| s.as_str()).unwrap_or("");
                let spec = format!("{{\"tx_id\":{},\"name\":\"{}\"}}", tx_id, sp);
                invoke_pakem("pakem.tx.savepoint", &spec)
            }
            "DB.rollback_to" => {
                let tx_id = args.get(0).map(|s| s.as_str()).unwrap_or("");
                let sp = args.get(1).map(|s| s.as_str()).unwrap_or("");
                let spec = format!("{{\"tx_id\":{},\"name\":\"{}\"}}", tx_id, sp);
                invoke_pakem("pakem.tx.rollback_to", &spec)
            }
            "Audit.record" | "Audit.log" => {
                let spec_str = if args.len() == 1 {
                    args[0].clone()
                } else {
                    args.join(":")
                };
                let p: Vec<&str> = spec_str.split(':').collect();
                if p.len() >= 3 {
                    let act = p[0].trim();
                    let atype = p[1].trim();
                    let aid = p[2].trim();
                    let note = if p.len() >= 4 { p[3].trim() } else { "" };
                    let payload = format!(
                        "{{\"action\":\"{}\",\"type\":\"{}\",\"id\":{},\"new\":\"{}\"}}",
                        act, atype, aid, note
                    );
                    invoke_pakem("pakem.audit.record", &payload)
                } else {
                    "{\"ok\":false,\"error\":\"invalid_audit_spec\"}".to_string()
                }
            }
            "Audit.history" => {
                let spec = args.first().map(|s| s.as_str()).unwrap_or("");
                invoke_pakem("pakem.audit.history", spec)
            }
            // Single Unified Math Facade: Math.calc("a * b")
            "Math.calc" | "Math.dec_mul" | "Math.dec_add" => {
                let expr = if args.len() >= 2 {
                    // Jika dipanggil Math.dec_mul(a, b) atau Math.calc(a, b), infer operator
                    let a = &args[0];
                    let b = &args[1];
                    let op = if target.contains("mul") { "*" } else { "+" };
                    format!("{} {} {}", a, op, b)
                } else {
                    args.first().cloned().unwrap_or_default()
                };
                invoke_pakem("pakem.math.calc", &expr)
            }
            "Security.hmac_sign" => {
                let sec = args.get(0).map(|s| s.as_str()).unwrap_or("");
                let msg = args.get(1).map(|s| s.as_str()).unwrap_or("");
                invoke_pakem("pakem.security.hmac_sign", &format!("{}:::{}", sec, msg))
            }
            "Security.verify_hmac" => {
                let sec = args.get(0).map(|s| s.as_str()).unwrap_or("");
                let msg = args.get(1).map(|s| s.as_str()).unwrap_or("");
                let sig = args.get(2).map(|s| s.as_str()).unwrap_or("");
                let ts = args.get(3).map(|s| s.as_str()).unwrap_or("");
                invoke_pakem("pakem.security.verify_hmac", &format!("{}:::{}:::{}:::{}", sec, msg, sig, ts))
            }
            // --- Enterprise Infrastructure Bridges (Kategori 2) ---
            "Cache.get" => {
                let key = args.first().map(|s| s.as_str()).unwrap_or("");
                invoke_pakem("pakem.cache.get", key)
            }
            "Cache.set" => {
                let key = args.first().map(|s| s.as_str()).unwrap_or("");
                let val = args.get(1).map(|s| s.as_str()).unwrap_or("");
                let ttl = args.get(2).map(|s| s.as_str()).unwrap_or("0");
                invoke_pakem("pakem.cache.set", &format!("{}:::{}:::{}", key, val, ttl))
            }
            "Cache.has" => {
                let key = args.first().map(|s| s.as_str()).unwrap_or("");
                invoke_pakem("pakem.cache.has", key)
            }
            "Cache.delete" | "Cache.forget" => {
                let key = args.first().map(|s| s.as_str()).unwrap_or("");
                invoke_pakem("pakem.cache.forget", key)
            }
            "Cache.remember" => {
                let key = args.first().map(|s| s.as_str()).unwrap_or("");
                let ttl = args.get(1).map(|s| s.as_str()).unwrap_or("0");
                let fallback = args.get(2).map(|s| s.as_str()).unwrap_or("");
                let cached = invoke_pakem("pakem.cache.get", key);
                if !cached.is_empty() {
                    cached
                } else {
                    invoke_pakem("pakem.cache.set", &format!("{}:::{}:::{}", key, fallback, ttl));
                    fallback.to_string()
                }
            }
            "Queue.push" => {
                let job = args.first().map(|s| s.as_str()).unwrap_or("default");
                let payload = args.get(1).map(|s| s.as_str()).unwrap_or("");
                invoke_pakem("pakem.queue.push", &format!("{}:::{}", job, payload))
            }
            "Storage.put" => {
                let path = args.first().map(|s| s.as_str()).unwrap_or("");
                let content = args.get(1).map(|s| s.as_str()).unwrap_or("");
                invoke_pakem("pakem.storage.put", &format!("{}:::{}", path, content))
            }
            "Storage.get" => {
                let path = args.first().map(|s| s.as_str()).unwrap_or("");
                invoke_pakem("pakem.storage.get", path)
            }
            "Storage.exists" => {
                let path = args.first().map(|s| s.as_str()).unwrap_or("");
                invoke_pakem("pakem.storage.exists", path)
            }
            "Storage.delete" => {
                let path = args.first().map(|s| s.as_str()).unwrap_or("");
                invoke_pakem("pakem.storage.delete", path)
            }
            "Auth.hash" => {
                let plain = args.first().map(|s| s.as_str()).unwrap_or("");
                invoke_pakem("pakem.auth.hash", plain)
            }
            "Auth.verify" => {
                let plain = args.first().map(|s| s.as_str()).unwrap_or("");
                let hash = args.get(1).map(|s| s.as_str()).unwrap_or("");
                invoke_pakem("pakem.auth.verify", &format!("{}:::{}", plain, hash))
            }
            "Session.get" => {
                let sess = args.first().map(|s| s.as_str()).unwrap_or("");
                let key = args.get(1).map(|s| s.as_str()).unwrap_or("");
                invoke_pakem("pakem.session.get", &format!("{}:::{}", sess, key))
            }
            "Session.set" => {
                let sess = args.first().map(|s| s.as_str()).unwrap_or("");
                let key = args.get(1).map(|s| s.as_str()).unwrap_or("");
                let val = args.get(2).map(|s| s.as_str()).unwrap_or("");
                invoke_pakem("pakem.session.set", &format!("{}:::{}:::{}", sess, key, val))
            }
            // Panggilan langsung pakem.*
            _ if target.starts_with("pakem.") => {
                invoke_pakem(target, args.first().map(|s| s.as_str()).unwrap_or(""))
            }
            _ => format!("unhandled_call:{}", target),
        }
    }
}

// --- Helper Functions (Pure Standard Library) ---
fn count_braces(line: &str) -> (i32, i32) {
    let mut opens = 0;
    let mut closes = 0;
    let mut in_str = false;
    for ch in line.chars() {
        if ch == '"' {
            in_str = !in_str;
        } else if !in_str {
            if ch == '{' { opens += 1; }
            if ch == '}' { closes += 1; }
        }
    }
    (opens, closes)
}

fn get_json_field(json_str: &str, key: &str) -> String {
    let needle = format!("\"{}\":", key);
    if let Some(pos) = json_str.find(&needle) {
        let mut start = pos + needle.len();
        let bytes = json_str.as_bytes();
        while start < bytes.len() && (bytes[start] == b' ' || bytes[start] == b'\t') {
            start += 1;
        }
        if start >= bytes.len() { return "".to_string(); }
        if bytes[start] == b'"' {
            let mut end = start + 1;
            while end < bytes.len() && bytes[end] != b'"' {
                end += 1;
            }
            return json_str[start+1..end].to_string();
        } else {
            let mut end = start;
            while end < bytes.len() && bytes[end] != b',' && bytes[end] != b'}' && bytes[end] != b']' && bytes[end] != b' ' {
                end += 1;
            }
            return json_str[start..end].to_string();
        }
    }
    "".to_string()
}

fn validate_rules(payload: &str, rules_str: &str) -> String {
    for rule in rules_str.split('|') {
        let rule = rule.trim();
        if let Some(colon) = rule.find(':') {
            let field = rule[..colon].trim();
            let cond = rule[colon+1..].trim();
            let val = get_json_field(payload, field);
            if cond == "required" && val.is_empty() {
                return format!("Field '{}' wajib diisi", field);
            } else if cond.starts_with("min:") {
                let min_val: i64 = cond[4..].trim().parse().unwrap_or(0);
                let num_val: i64 = val.parse().unwrap_or(0);
                if num_val < min_val {
                    return format!("Field '{}' minimal bernilai {}", field, min_val);
                }
            }
        }
    }
    "".to_string()
}

fn format_json_kv(spec: &str) -> String {
    let mut parts = Vec::new();
    for pair in spec.split('|') {
        let pair = pair.trim();
        if let Some(colon) = pair.find(':') {
            let k = pair[..colon].trim();
            let v = pair[colon+1..].trim();
            if v == "true" || v == "false" || v == "null" {
                parts.push(format!("\"{}\":{}", k, v));
            } else if let Ok(n) = v.parse::<i64>() {
                parts.push(format!("\"{}\":{}", k, n));
            } else if v.starts_with('{') && v.ends_with('}') {
                parts.push(format!("\"{}\":{}", k, v));
            } else if v.starts_with('[') && v.ends_with(']') {
                parts.push(format!("\"{}\":{}", k, v));
            } else {
                parts.push(format!("\"{}\":\"{}\"", k, v.trim_matches('"')));
            }
        }
    }
    format!("{{{}}}", parts.join(","))
}

fn parse_statements(lines: &[String]) -> Vec<Stmt> {
    let mut stmts = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].trim();
        if line.is_empty() || line.starts_with("//") {
            i += 1;
            continue;
        }

        // Multi-line or single-line IF statement
        if line.starts_with("if ") {
            if line.contains('{') && line.ends_with('}') {
                let ob = line.find('{').unwrap();
                let cond_str = line[3..ob].trim();
                let inner = line[ob+1..line.len()-1].trim();
                let cond = parse_cond(cond_str);
                let inner_stmt = parse_stmt(inner);
                stmts.push(Stmt::If { cond, body: vec![inner_stmt] });
                i += 1;
                continue;
            } else if line.ends_with('{') {
                let ob = line.find('{').unwrap();
                let cond_str = line[3..ob].trim();
                let cond = parse_cond(cond_str);
                let mut body_lines = Vec::new();
                let mut depth = 1;
                i += 1;
                while i < lines.len() && depth > 0 {
                    let cur = lines[i].trim();
                    let (o, c) = count_braces(cur);
                    let new_depth = depth + o - c;
                    if new_depth <= 0 {
                        depth = 0;
                    } else {
                        depth = new_depth;
                        if !cur.is_empty() && !cur.starts_with("//") {
                            body_lines.push(cur.to_string());
                        }
                    }
                    i += 1;
                }
                let body = parse_statements(&body_lines);
                stmts.push(Stmt::If { cond, body });
                continue;
            }
        }

        if line == "}" {
            i += 1;
            continue;
        }

        stmts.push(parse_stmt(line));
        i += 1;
    }
    stmts
}

fn parse_stmt(line: &str) -> Stmt {
    let line = line.trim();
    if line.starts_with("var ") {
        if let Some(eq) = line.find('=') {
            let name = line[4..eq].trim().to_string();
            let expr = parse_expr(line[eq+1..].trim());
            return Stmt::VarDecl { name, expr };
        }
    }
    if line.starts_with("return ") {
        let expr = parse_expr(line[7..].trim());
        return Stmt::Return(expr);
    }
    if line.starts_with("if ") && line.contains('{') && line.ends_with('}') {
        let ob = line.find('{').unwrap();
        let cond_str = line[3..ob].trim();
        let inner = line[ob+1..line.len()-1].trim();
        let cond = parse_cond(cond_str);
        let inner_stmt = parse_stmt(inner);
        return Stmt::If { cond, body: vec![inner_stmt] };
    }
    Stmt::Expr(parse_expr(line))
}

fn parse_cond(cond: &str) -> Condition {
    let cond = cond.trim();
    if let Some(pos) = cond.find("||") {
        let left = parse_cond(cond[..pos].trim());
        let right = parse_cond(cond[pos+2..].trim());
        return Condition::Or(Box::new(left), Box::new(right));
    }
    if let Some(pos) = cond.find("&&") {
        let left = parse_cond(cond[..pos].trim());
        let right = parse_cond(cond[pos+2..].trim());
        return Condition::And(Box::new(left), Box::new(right));
    }
    if let Some(pos) = cond.find("==") {
        let left = parse_expr(cond[..pos].trim());
        let right = parse_expr(cond[pos+2..].trim());
        Condition::Eq(left, right)
    } else if let Some(pos) = cond.find("!=") {
        let left = parse_expr(cond[..pos].trim());
        let right = parse_expr(cond[pos+2..].trim());
        Condition::Neq(left, right)
    } else if let Some(pos) = cond.find('>') {
        let left = parse_expr(cond[..pos].trim());
        let right = parse_expr(cond[pos+1..].trim());
        Condition::Gt(left, right)
    } else if let Some(pos) = cond.find('<') {
        let left = parse_expr(cond[..pos].trim());
        let right = parse_expr(cond[pos+1..].trim());
        Condition::Lt(left, right)
    } else {
        Condition::Truthy(parse_expr(cond))
    }
}

fn parse_expr(expr: &str) -> Expr {
    let t = expr.trim();
    if t.is_empty() {
        return Expr::Literal("".to_string());
    }

    let mut in_str = false;
    let mut depth = 0;
    let mut plus_pos = None;
    for (i, ch) in t.char_indices() {
        if ch == '"' {
            in_str = !in_str;
        } else if !in_str {
            if ch == '(' { depth += 1; }
            else if ch == ')' { depth -= 1; }
            else if ch == '+' && depth == 0 {
                plus_pos = Some(i);
            }
        }
    }

    if let Some(plus) = plus_pos {
        let left = parse_expr(t[..plus].trim());
        let right = parse_expr(t[plus+1..].trim());
        return Expr::Concat(Box::new(left), Box::new(right));
    }

    if let Some(lp) = t.find('(') {
        if t.ends_with(')') {
            let target = t[..lp].trim().to_string();
            let raw_args = t[lp+1..t.len()-1].trim();
            let args = split_args(raw_args).into_iter().map(|s| parse_expr(&s)).collect();
            return Expr::Call { target, args };
        }
    }

    if t.starts_with('"') && t.ends_with('"') && t.len() >= 2 {
        let unquoted = t[1..t.len()-1]
            .replace("\\\"", "\"")
            .replace("\\n", "\n");
        return Expr::Literal(unquoted);
    }

    Expr::Var(t.to_string())
}

fn split_args(s: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut in_str = false;
    let mut depth = 0;
    let mut start = 0;
    for (i, ch) in s.char_indices() {
        if ch == '"' {
            in_str = !in_str;
        } else if !in_str {
            if ch == '(' { depth += 1; }
            else if ch == ')' { depth -= 1; }
            else if ch == ',' && depth == 0 {
                args.push(s[start..i].trim().to_string());
                start = i + 1;
            }
        }
    }
    if start < s.len() {
        let rem = s[start..].trim();
        if !rem.is_empty() {
            args.push(rem.to_string());
        }
    }
    args
}

fn print_ai_guide_json() {
    print!("{}", r#"{
  "name": "batik",
  "version": "1.0.0-enterprise",
  "language": "Batik Script (.btk)",
  "engine": "Batik-RS Native Orchestrator × Pakem-RS Core",
  "runtime_architecture": "Pure Rust Lock-Free Multi-Threaded Engine (Machin-deprecated)",
  "philosophy": "Write like PHP/Laravel, Run at Rust Speed with Zero Compile Time",
  "conventions": {
    "routes": "routes/web.btk & routes/api.btk",
    "controllers": "app/Controllers/*Controller.btk",
    "models": "app/Models/*.btk",
    "views": "resources/views/*.blade.html"
  },
  "verbs": [
    {"method": "GET", "hook": "on \"get:/path\" (req) { ... }", "desc": "Handle HTTP GET request / Read data"},
    {"method": "POST", "hook": "on \"post:/path\" (req) { ... }", "desc": "Handle HTTP POST request / Create data / Action"},
    {"method": "DELETE", "hook": "on \"delete:/path\" (req) { ... }", "desc": "Handle HTTP DELETE request / Remove data"},
    {"method": "RPC", "hook": "on \"post:/api/rpc/:action\" (req) { ... }", "desc": "Hardware & backend procedures (ESC/POS receipt)"}
  ],
  "request_helpers": [
    {"fn": "req.input(\"field\")", "returns": "string", "desc": "Extract specific input field from body/form"},
    {"fn": "req.all()", "returns": "string (JSON)", "desc": "Extract full request payload"},
    {"fn": "req.validate(\"rule1|rule2\")", "returns": "error string or empty", "desc": "Declarative validator: required, min:value"},
    {"fn": "req.error(\"message\")", "returns": "JSON error response", "desc": "Formatted error response {'ok':false,'error':msg}"},
    {"fn": "req.ok()", "returns": "JSON success response", "desc": "Formatted success response {'ok':true}"}
  ],
  "financial_facades": [
    {"fn": "DB.connect(\"sqlite:///path.sqlite\")", "desc": "Connect SQL database pool (SQLite / Postgres / MySQL)"},
    {"fn": "DB.execute(\"SQL\")", "desc": "Execute DDL/DML outside transaction"},
    {"fn": "DB.begin()", "desc": "Start ACID transaction -> returns {'ok':true,'tx_id':id}"},
    {"fn": "DB.commit(tx_id)", "desc": "Commit atomic transaction"},
    {"fn": "DB.rollback(tx_id)", "desc": "Rollback atomic transaction"},
    {"fn": "DB.tx_execute(tx_id, \"SQL\")", "desc": "Execute SQL query inside transaction handle"},
    {"fn": "DB.tx_decrement(tx_id, \"table:key_col:key_val:col:amt\")", "desc": "Atomic anti-race debit update"},
    {"fn": "DB.tx_increment(tx_id, \"table:key_col:key_val:col:amt\")", "desc": "Atomic anti-race credit update"},
    {"fn": "DB.savepoint(tx_id, \"chk\")", "desc": "Create transaction savepoint"},
    {"fn": "DB.rollback_to(tx_id, \"chk\")", "desc": "Partial rollback to savepoint"},
    {"fn": "Audit.record(\"ACTION\", \"table\", \"id\", \"note\")", "desc": "Append immutable audit trail ledger"},
    {"fn": "Audit.history(\"table:id\")", "desc": "Fetch audit trail history for record"}
  ],
  "math_security": [
    {"fn": "Math.calc(\"a * b\")", "desc": "Unified financial math evaluator: +, -, *, / (Banker's rounding)"},
    {"fn": "Security.hmac_sign(key, data)", "desc": "Generate HMAC-SHA256 hex signature"},
    {"fn": "Security.verify_hmac(key, data, sig, [ts])", "desc": "Verify HMAC-SHA256 signature with anti-replay timestamp"}
  ],
  "enterprise_utilities": [
    {"fn": "Cache.set(key, val, ttl)", "desc": "Store item in cache with TTL seconds"},
    {"fn": "Cache.get(key)", "desc": "Retrieve cached value by key"},
    {"fn": "Cache.has(key)", "desc": "Check if cache key exists ('true'/'false')"},
    {"fn": "Cache.delete(key)", "desc": "Evict item from cache"},
    {"fn": "Cache.remember(key, ttl, fallback)", "desc": "Get cached value or store and return fallback"},
    {"fn": "Queue.push(job, payload)", "desc": "Dispatch asynchronous background job"},
    {"fn": "Storage.put(path, content)", "desc": "Save file contents into local storage"},
    {"fn": "Storage.get(path)", "desc": "Read file contents from local storage"},
    {"fn": "Storage.exists(path)", "desc": "Check file existence ('true'/'false')"},
    {"fn": "Storage.delete(path)", "desc": "Delete file from local storage"},
    {"fn": "Auth.hash(password)", "desc": "Hash password using secure algorithm"},
    {"fn": "Auth.verify(password, hash)", "desc": "Verify plain password against hash ('true'/'false')"},
    {"fn": "Session.set(sess, key, val)", "desc": "Set session key-value attribute"},
    {"fn": "Session.get(sess, key)", "desc": "Get session attribute value"}
  ],
  "orm_facade": [
    {"fn": "Model.all(\"table\")", "desc": "Fetch records with safety cap (default 100, custom table:limit max 1000)"},
    {"fn": "Model.find(\"table:id\")", "desc": "Fetch single record by primary key"},
    {"fn": "Model.create(\"table\", req.all())", "desc": "Insert new active record (auto ID & UUID)"},
    {"fn": "Model.delete(\"table:id\")", "desc": "Delete record by ID"},
    {"fn": "Model.with(\"parent:child:fk\")", "desc": "Eager loading relation (N+1 query free)"}
  ],
  "modular_import": "import \"relative/path/to/module.btk\""
}
"#);
}

fn print_ai_guide_text() {
    println!("Batik-RS 1.0.0-enterprise — Declarative Hook-Driven Architecture (.btk) × Pakem-RS");
    println!("Architecture: Pure Rust Native Orchestrator (Multi-Threaded Lock-Free)");
    println!("Philosophy  : Write like PHP/Laravel, Run at Rust Speed with Zero Compile Time");
    println!();
    println!("ORIENTATION FOR AGENTS & CODING AI:");
    println!("Humans state intent; agents read and write .btk modules. The runner (batik-rs) is an ultra-lightweight");
    println!("orchestrator linking pre-compiled Pakem-RS (libpakem.so). All business rules, controllers, routes,");
    println!("and validations run hot-swappable in .btk without recompile, executing across all CPU cores.");
    println!();
    println!("DIRECTORY STRUCTURE (Laravel Style):");
    println!("  routes/web.btk       Web view routes (HTML Blade rendering via pakem.blade.render)");
    println!("  routes/api.btk       API routes composing controllers via import");
    println!("  app/Controllers/    Domain controller handlers (*Controller.btk)");
    println!("  resources/views/    Blade template files (*.blade.html)");
    println!("  app.btk              Kernel entrypoint (imports routes & calls serve('addr'))");
    println!();
    println!("EXPLICIT HTTP HOOKS:");
    println!("  on \"get:/api/data/products\" (req) {{ return Model.all(\"products\") }}");
    println!("  on \"post:/api/data/products\" (req) {{");
    println!("      var err = req.validate(\"name:required|price:min:5000\")");
    println!("      if err != \"\" {{ return req.error(err) }}");
    println!("      return Model.create(\"products\", req.all())");
    println!("  }}");
    println!("  on \"delete:/api/data/products\" (req) {{ return Model.delete(\"products:\" + req.all()) }}");
    println!();
    println!("FINANCIAL ACID TRANSACTIONS:");
    println!("  var tx = DB.begin()");
    println!("  var tx_id = json_get(tx, \"tx_id\")");
    println!("  DB.tx_decrement(tx_id, \"accounts:code:ACC-001:balance:1000\")");
    println!("  DB.tx_increment(tx_id, \"accounts:code:ACC-002:balance:1000\")");
    println!("  DB.commit(tx_id)");
    println!();
    println!("REQUEST BUNDLE (req):");
    println!("  req.input(\"field\")             Extract field value");
    println!("  req.all()                     Get full raw payload JSON string");
    println!("  req.validate(\"name:required|price:min:5000\")   Declarative validation");
    println!("  req.error(\"message\")          Emit formatted JSON error");
    println!("  req.ok()                      Emit formatted JSON success");
    println!();
    println!("ORM FACADE & RELATIONS:");
    println!("  Model.all(\"table\")            Fetch records with anti-OOM safety cap (default 100, max 1000)");
    println!("  Model.find(\"table:id\")        Find record by ID");
    println!("  Model.create(\"table\", data)   Insert record (auto ID & UUID v4)");
    println!("  Model.delete(\"table:id\")      Delete record");
    println!("  Model.with(\"parent:child:fk\")  Eager load relation without N+1 query");
    println!();
    println!("FINANCIAL MATH & SECURITY:");
    println!("  Math.calc(\"a * b\")            Unified financial math evaluator (+, -, *, /) with Banker's rounding");
    println!("  Security.hmac_sign(key, data)   Generate HMAC-SHA256 hex signature");
    println!("  Security.verify_hmac(...)       Verify HMAC signature with anti-replay timestamp");
    println!();
    println!("ENTERPRISE UTILITIES (Cache, Queue, Storage, Auth):");
    println!("  Cache.set(key, val, ttl)      Cache data with TTL seconds");
    println!("  Cache.get(key)                Retrieve cached value");
    println!("  Queue.push(job, payload)      Dispatch asynchronous background job");
    println!("  Storage.put(path, content)    Save file contents into local storage");
    println!("  Storage.get(path)             Read file contents from local storage");
    println!("  Auth.hash(password)           Hash password securely (Argon2 / BCrypt)");
    println!("  Auth.verify(password, hash)   Verify password against hash ('true'/'false')");
    println!("  Session.set(sess, key, val)   Set session attribute");
    println!("  Session.get(sess, key)        Get session attribute");
    println!();
    println!("MODULAR IMPORT:");
    println!("  import \"path/to/file.btk\"     Circular-import safe multi-file composition");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 2 {
        let cmd = &args[1];
        if cmd == "guide" || cmd == "--guide" || cmd == "-g" {
            if args.len() >= 3 && args[2] == "--text" {
                print_ai_guide_text();
            } else {
                print_ai_guide_json();
            }
            return;
        }
        if cmd == "help" || cmd == "--help" || cmd == "-h" {
            println!("Usage: batik [guide [--text] | <entry_file.btk>]");
            return;
        }
    }

    let entry_file = if args.len() >= 2 {
        &args[1]
    } else {
        "app.btk"
    };

    println!("⚡ Batik Pure Orchestrator Runner (Rust) v1.0.0-enterprise");
    let srv_addr = match ENGINE.load_file(entry_file) {
        Ok(Some(addr)) => addr,
        Ok(None) => "".to_string(),
        Err(e) => {
            eprintln!("Error loading {}: {}", entry_file, e);
            std::process::exit(1);
        }
    };

    if !srv_addr.is_empty() {
        println!("[.btk] starting pre-compiled Pakem-RS server on http://{}", srv_addr);
        // Panggil pakem.http.serve yang sudah pre-compiled di libpakem.so
        invoke_pakem("pakem.http.serve", &srv_addr);
    } else {
        // Cek apakah ada parameter --hook <hook_name> [payload]
        let mut hook_to_run = None;
        let mut hook_payload = "{}".to_string();
        let mut i = 2;
        while i < args.len() {
            if args[i] == "--hook" || args[i] == "-h" {
                if i + 1 < args.len() {
                    hook_to_run = Some(args[i + 1].clone());
                    if i + 2 < args.len() {
                        hook_payload = args[i + 2].clone();
                    }
                }
                break;
            }
            i += 1;
        }

        if let Some(hook) = hook_to_run {
            println!("[.btk] executing hook: '{}' with payload: {}", hook, hook_payload);
            let res = ENGINE.dispatch(&hook, &hook_payload);
            println!("\nResult:\n{}", res);
        }
    }
}
