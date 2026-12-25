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
        parse(self.0.order(&ops.to_string())).map_err(a2a_logic::order_error)
    }
    fn text(&self, id: &str, text_type: &str) -> Result<String, String> {
        self.0.text(id, text_type)
    }
    fn may(&self, id: &str, art: &str) -> Result<bool, String> {
        // the fallback room only counts for `create@…` asked on an object that is no room; the
        // module asks it on rooms
        self.0.may(id, art, None)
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
    fn create_agent_account(&self, name: &str, room: &str) -> Result<String, String> {
        self.0.create_agent_account(name, room)
    }
    fn issue_redeem_code(&self, account: &str, ttl_minutes: u32) -> Result<Value, String> {
        parse(self.0.issue_redeem_code(account, ttl_minutes))
    }
    fn deactivate_account(&self, account: &str) -> Result<(), String> {
        self.0.deactivate_account(account)
    }
    fn revoke_tokens(&self, account: &str) -> Result<u32, String> {
        self.0.revoke_tokens(account)
    }
    fn account_info(&self, account: &str) -> Result<Value, String> {
        parse(self.0.account_info(account))
    }
    fn set_sponsor(&self, account: &str, sponsor: &str) -> Result<(), String> {
        self.0.set_sponsor(account, sponsor)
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
        // operations that also act or read as the module's carrier; the list matches `module.ts`
        let as_carrier = [
            "createTeam",
            "invite",
            "join",
            "leave",
            "send",
            "setSelfImage",
            "markHandled",
            "addAgent",
            "issueCode",
            "removeAgent",
            "transferSponsor",
            "releaseAccount",
            "requestRights",
            "decide",
            "withdraw",
            "revokeRights",
            "sendCard",
            "withdrawCard",
            "answer",
            "cards",
            "card",
            "peers",
            "agents",
            "requests",
            "guard",
            "check",
            "migrate",
        ];
        let out = if as_carrier.contains(&op.as_str()) {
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
                "addAgent" => a2a_logic::agents::add_agent(&caller, &sys, &p),
                "issueCode" => a2a_logic::agents::issue_code(&caller, &sys, &p),
                "removeAgent" => a2a_logic::agents::remove_agent(&caller, &sys, &p),
                "transferSponsor" => a2a_logic::agents::transfer_sponsor(&caller, &sys, &p),
                "releaseAccount" => a2a_logic::release::release_account(&caller, &sys, &p),
                "requestRights" => a2a_logic::requests::request_rights(&caller, &sys, &p),
                "decide" => a2a_logic::requests::decide(&caller, &sys, &p),
                "withdraw" => a2a_logic::requests::withdraw(&caller, &sys, &p),
                "revokeRights" => a2a_logic::requests::revoke_rights(&caller, &sys, &p),
                "sendCard" => a2a_logic::cards::send_card(&caller, &sys, &p),
                "withdrawCard" => a2a_logic::cards::withdraw_card(&caller, &sys, &p),
                "answer" => a2a_logic::cards::answer(&caller, &sys, &p),
                "cards" => a2a_logic::cards::cards(&caller, &sys, &p),
                "card" => a2a_logic::cards::card(&caller, &sys, &p),
                "peers" => a2a_logic::peers(&caller, &sys, &p),
                "agents" => a2a_logic::agents::agents(&caller, &sys, &p),
                "requests" => a2a_logic::requests::requests(&caller, &sys, &p),
                // the hooks at the end of an order and at an upgrade run as the carrier
                "check" => a2a_logic::check::check(&sys, &p),
                "migrate" => a2a_logic::migrate::migrate(&sys, &p),
                // only `guard` is left of `as_carrier`
                _ => a2a_logic::guard(&caller, &sys, &p),
            }
        } else {
            match op.as_str() {
                "me" => a2a_logic::me(&caller, &p),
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
