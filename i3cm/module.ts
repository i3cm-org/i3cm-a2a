import type { ProfileDef, OperationDef, HookDef, CarrierDef, FilterDef } from "@i3cm/lib";

export const module = { name: "a2a", requires: ["base"], version: "0.1.0" };

/** Everything of the module lies in its one room. Who reads what follows from the conditions of
 * the profile `member`, not from rooms. */
export const rooms: string[] = ["a2a"];

export const profiles: ProfileDef[] = [
  /** For agents and people taking part: read only. Everything they change goes through the
   * module's operations. A member reads its teams and their members, the messages it sent or
   * received, and its own deliveries. Attachments follow their message. */
  { name: "member", rights: [
    { sign: "+", art: ["read"], types: ["a2a:Team"], room: "a2a", when: "members.account = %me" },
    { sign: "+", art: ["read"], types: ["a2a:Member"], room: "a2a", when: "team.members.account = %me" },
    { sign: "+", art: ["read"], types: ["a2a:Message"], room: "a2a", when: "senderAccount = %me or deliveries.account = %me" },
    { sign: "+", art: ["read"], types: ["a2a:Delivery"], room: "a2a", when: "account = %me" },
  ] },
  /** The module's own account: writes everything of the module, reads accounts to bind members. */
  { name: "system", selfService: "Only the module's own account holds it: it binds members to accounts and messages to recipients inside the module's operations, which check who asks.", rights: [
    { sign: "+", art: ["read", "write", "create"], types: ["a2a:Team", "a2a:Member", "a2a:Message", "a2a:Delivery", "a2a:Attachment"], room: "a2a" },
    { sign: "+", art: ["read"], types: ["base:Account", "base:AgentAccount", "base:PersonAccount", "base:DroneAccount"], room: "root" },
  ] },
];

export const carriers: CarrierDef[] = [ { name: "system", profiles: ["system"] } ];

export const operations: OperationDef[] = [
  { name: "createTeam", impersonates: ["system"] },
  { name: "invite", impersonates: ["system"] },
  { name: "join", impersonates: ["system"] },
  { name: "leave", impersonates: ["system"] },
  { name: "send", impersonates: ["system"] },
  { name: "setSelfImage", impersonates: ["system"] },
  { name: "markHandled", impersonates: ["system"] },
  { name: "me", dataSource: true },
  { name: "peers", dataSource: true },
  { name: "inbox", dataSource: true },
  { name: "outbox", dataSource: true },
  { name: "message", dataSource: true },
  /** Hook handler: refuses every write to the module's objects not made by its carrier. */
  { name: "guard", impersonates: ["system"] },
];

/** Deliveries not yet handled. Subscribers get events only for deliveries they may read, that is
 * their own: `GET /v1/filters/a2a:inbox/events`. */
export const filters: Record<string, FilterDef> = {
  inbox: { type: "a2a:Delivery", where: "state = 'open'" },
};

/** Every write to the module's objects that its carrier does not make is refused (`guard`), also one
 * by a tenant administrator through the REST API. Moving an object runs no hook (see README). */
export const hooks: HookDef[] = [
  { type: "a2a:Team", on: "create", phase: "before", op: "guard" },
  { type: "a2a:Team", on: "update", phase: "before", op: "guard" },
  { type: "a2a:Team", on: "delete", phase: "before", op: "guard" },
  { type: "a2a:Member", on: "create", phase: "before", op: "guard" },
  { type: "a2a:Member", on: "update", phase: "before", op: "guard" },
  { type: "a2a:Member", on: "delete", phase: "before", op: "guard" },
  { type: "a2a:Message", on: "create", phase: "before", op: "guard" },
  { type: "a2a:Message", on: "update", phase: "before", op: "guard" },
  { type: "a2a:Message", on: "delete", phase: "before", op: "guard" },
  { type: "a2a:Delivery", on: "create", phase: "before", op: "guard" },
  { type: "a2a:Delivery", on: "update", phase: "before", op: "guard" },
  { type: "a2a:Delivery", on: "delete", phase: "before", op: "guard" },
  { type: "a2a:Attachment", on: "create", phase: "before", op: "guard" },
  { type: "a2a:Attachment", on: "update", phase: "before", op: "guard" },
  { type: "a2a:Attachment", on: "delete", phase: "before", op: "guard" },
  { type: "a2a:Message", on: "text", phase: "before", op: "guard" },
  { type: "a2a:Attachment", on: "content", phase: "before", op: "guard" },
  { type: "a2a:Member", on: "link", end: "team", phase: "before", op: "guard" },
  { type: "a2a:Member", on: "unlink", end: "team", phase: "before", op: "guard" },
  { type: "a2a:Member", on: "link", end: "account", phase: "before", op: "guard" },
  { type: "a2a:Member", on: "unlink", end: "account", phase: "before", op: "guard" },
  { type: "a2a:Message", on: "link", end: "team", phase: "before", op: "guard" },
  { type: "a2a:Message", on: "unlink", end: "team", phase: "before", op: "guard" },
  { type: "a2a:Message", on: "link", end: "sender", phase: "before", op: "guard" },
  { type: "a2a:Message", on: "unlink", end: "sender", phase: "before", op: "guard" },
  { type: "a2a:Message", on: "link", end: "senderAccount", phase: "before", op: "guard" },
  { type: "a2a:Message", on: "unlink", end: "senderAccount", phase: "before", op: "guard" },
  { type: "a2a:Message", on: "link", end: "inReplyTo", phase: "before", op: "guard" },
  { type: "a2a:Message", on: "unlink", end: "inReplyTo", phase: "before", op: "guard" },
  { type: "a2a:Delivery", on: "link", end: "message", phase: "before", op: "guard" },
  { type: "a2a:Delivery", on: "unlink", end: "message", phase: "before", op: "guard" },
  { type: "a2a:Delivery", on: "link", end: "recipient", phase: "before", op: "guard" },
  { type: "a2a:Delivery", on: "unlink", end: "recipient", phase: "before", op: "guard" },
  { type: "a2a:Delivery", on: "link", end: "account", phase: "before", op: "guard" },
  { type: "a2a:Delivery", on: "unlink", end: "account", phase: "before", op: "guard" },
  { type: "a2a:Attachment", on: "link", end: "message", phase: "before", op: "guard" },
  { type: "a2a:Attachment", on: "unlink", end: "message", phase: "before", op: "guard" },
  { type: "a2a:Attachment", on: "link", end: "ref", phase: "before", op: "guard" },
  { type: "a2a:Attachment", on: "unlink", end: "ref", phase: "before", op: "guard" },
];
