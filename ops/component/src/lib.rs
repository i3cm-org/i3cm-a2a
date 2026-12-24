//! The a2a module's code as a WebAssembly component (world `i3cm:module`): dispatches operations
//! by name to `a2a-logic`, with the kernel's connection as host.

wit_bindgen::generate!({ path: "../wit", world: "module" });

use a2a_logic::Host;
use serde_json::{Value, json};

struct A2a;

/// The kernel's connection of the call, or a handle of the module's carrier.
struct Kernel<'a>(&'a Connection);

fn parse(text: Result<String, String>) -> Result<Value, String> {
    serde_json::from_str(&text?).map_err(|e| e.to_string())
}

impl Host for Kernel<'_> {
    fn me(&self) -> String {
        self.0.me()
    }
    fn get(&self, id: &str) -> Result<Value, String> {
        parse(self.0.get(id))
    }
    fn query(&self, t: &str, filter: &Value) -> Result<Value, String> {
        parse(self.0.query(t, &filter.to_string()))
    }
    fn ends(&self, id: &str, end: &str, offset: u32, limit: u32) -> Result<Vec<String>, String> {
        let v = parse(self.0.ends(id, end, offset, limit))?;
        Ok(v.as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default())
    }
    fn order(&self, ops: &Value) -> Result<Value, String> {
        parse(self.0.order(&ops.to_string()))
    }
    fn text(&self, id: &str, text_type: &str) -> Result<String, String> {
        self.0.text(id, text_type)
    }
    fn may(&self, id: &str, art: &str) -> Result<bool, String> {
        self.0.may(id, art)
    }
    fn upload(&self, ticket: &str) -> Result<Vec<u8>, String> {
        self.0.upload(ticket)
    }
    fn content_ticket(&self, id: &str) -> Result<String, String> {
        self.0.content_ticket(id)
    }
    fn rooms(&self) -> Result<Value, String> {
        parse(self.0.rooms())
    }
    fn now_ms(&self) -> Result<i64, String> {
        let since = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?;
        Ok(since.as_millis() as i64)
    }
}

impl Guest for A2a {
    fn run(conn: &Connection, op: String, params: String) -> Result<String, String> {
        let p: Value = match serde_json::from_str(&params) {
            Ok(v @ Value::Object(_)) => v,
            Ok(Value::Null) => json!({}),
            _ => {
                return Err(a2a_logic::error(
                    "a2a.bad_parameters",
                    400,
                    "the parameters are a JSON object",
                    "Send a JSON object as the request body.",
                    json!({}),
                ));
            }
        };
        let caller = Kernel(conn);
        // operations that write act as the module's carrier; the list matches `module.ts`
        let writes = [
            "createTeam",
            "invite",
            "join",
            "leave",
            "send",
            "setSelfImage",
            "markHandled",
            "guard",
            "migrate",
        ];
        let out = if writes.contains(&op.as_str()) {
            let carrier = conn.impersonate("system")?;
            let sys = Kernel(&carrier);
            match op.as_str() {
                "createTeam" => a2a_logic::create_team(&caller, &sys, &p),
                "invite" => a2a_logic::invite(&caller, &sys, &p),
                "join" => a2a_logic::join(&caller, &sys, &p),
                "leave" => a2a_logic::leave(&caller, &sys, &p),
                "send" => a2a_logic::send(&caller, &sys, &p),
                "setSelfImage" => a2a_logic::set_self_image(&caller, &sys, &p),
                "markHandled" => a2a_logic::mark_handled(&caller, &sys, &p),
                // the upgrade hook runs as the carrier
                "migrate" => a2a_logic::migrate::migrate(&sys, &p),
                // only `guard` is left of `writes`
                _ => a2a_logic::guard(&caller, &sys, &p),
            }
        } else {
            match op.as_str() {
                "me" => a2a_logic::me(&caller, &p),
                "peers" => a2a_logic::peers(&caller, &p),
                "inbox" => a2a_logic::inbox(&caller, &p),
                "outbox" => a2a_logic::outbox(&caller, &p),
                "message" => a2a_logic::message(&caller, &p),
                other => Err(a2a_logic::error(
                    "a2a.unknown_operation",
                    404,
                    "no such operation",
                    "See the operations in the module's README.",
                    json!({ "op": other }),
                )),
            }
        };
        out.map(|v| v.to_string())
    }
}

export!(A2a);
