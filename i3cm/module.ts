import type { ProfileDef, OperationDef, HookDef, CarrierDef, FilterDef } from "@i3cm/lib";

export const module = { name: "a2a", requires: ["base"], version: "0.2.0" };

/** The module's own room. Below it the module's carrier creates, at run time, one room per team
 * and below each team room one room per member (its mailbox). Rights act at these rooms: nothing
 * of the module carries a condition. */
export const rooms: string[] = ["a2a"];

/** Who a profile is meant for (kernel 0.12): `person` is assigned to people by hand, `account` to
 * drones and carriers, `data` arises from data (the module's code assigns it). */
type Assign = "person" | "account" | "data";

/** Profiles. The data profiles name the room `a2a`; the module assigns them at a team room or a
 * mailbox room, where every right of the profile acts at that room. No user profile carries
 * `grant`, `place`, `remove`, `write`, `delete`, `freeze` or a block: users change nothing
 * directly, everything goes through the module's operations. */
export const profiles: (ProfileDef & { assign?: Assign })[] = [
  /** Assigned at a team room to the team's group: the active members read the team and its
   * members. Messages are not named, so this profile reaches no mailbox content. */
  { name: "teamReader", assign: "data", rights: [
    { sign: "+", art: ["read"], types: ["a2a:Team", "a2a:Member"], room: "a2a" },
  ] },
  /** Assigned at a mailbox room to the member's account: the account reads its member, the
   * messages it sent or received, their attachments and its own deliveries. */
  { name: "mailbox", assign: "data", rights: [
    { sign: "+", art: ["read"], types: ["a2a:Member", "a2a:Message", "a2a:Delivery", "a2a:Attachment"], room: "a2a" },
  ] },
  /** Assigned to people (or a group of people) by a tenant administrator: may start a team.
   * No object of `a2a:Founding` ever exists; `create` on it is only asked. */
  { name: "founder", assign: "person", rights: [
    { sign: "+", art: ["create"], types: ["a2a:Founding"], room: "a2a" },
  ] },
  /** The module's own account: builds team and mailbox rooms, groups and assignments, writes and
   * freezes the module's objects, reads accounts to bind members. */
  { name: "system", assign: "account", selfService: "Only the module's own account holds it: it binds members to accounts and messages to mailboxes inside the module's operations, which check who asks.", rights: [
    { sign: "+", art: ["read", "write", "create", "place", "remove", "freeze"], types: ["a2a:Team", "a2a:Member", "a2a:Message", "a2a:Delivery", "a2a:Attachment", "a2a:Founding"], room: "a2a" },
    { sign: "+", art: ["read", "create", "place", "remove"], types: ["base:Room"], room: "a2a" },
    { sign: "+", art: ["read", "create", "grant"], types: ["base:Group"], room: "a2a" },
    { sign: "+", art: ["read", "grant", "delete"], types: ["base:GroupMembership"], room: "a2a" },
    { sign: "+", art: ["read", "grant"], types: ["base:Assignment"], room: "a2a" },
    { sign: "+", art: ["read"], types: ["base:AgentAccount"], room: "a2a" },
    { sign: "+", art: ["read"], types: ["base:Account", "base:AgentAccount", "base:PersonAccount", "base:DroneAccount", "base:Room"], room: "root" },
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
  { name: "guard", impersonates: ["system"], hookOnly: true },
  /** Upgrade hook: moves the data of version 0.1 into team and mailbox rooms, in sections. */
  { name: "migrate", impersonates: ["system"], hookOnly: true },
];

/** Deliveries not yet handled. Subscribers get events only for deliveries they may read, that is
 * those in their own mailboxes: `GET /v1/filters/a2a:inbox/events`. */
export const filters: Record<string, FilterDef> = {
  inbox: { type: "a2a:Delivery", where: "state = 'open'" },
};

/** Pages of the module (kernel 0.12, pages per level). */
interface PageDef {
  name: string;
  level: "work" | "self" | "useradmin" | "moduleadmin" | "tenantadmin" | "operator";
  titleKey: string;
  order?: number;
  requires?: { profiles?: string[]; may?: { art: string; type: string; room: string }; tenantAdmin?: boolean };
}

export const pages: PageDef[] = [
  { name: "main", level: "work", titleKey: "a2a-page-main", order: 0,
    requires: { profiles: ["a2a:mailbox", "a2a:teamReader", "a2a:founder"] } },
];

/** Every write to the module's objects that its carrier does not make is refused (`guard`), also one
 * by a tenant administrator through the REST API. A sent message is frozen (`@autoFreeze`), so its
 * updates, texts and deletion are refused by the kernel itself. Placing, removing and moving run
 * no hook (see the documentation). */
export const hooks: HookDef[] = [
  { type: "a2a:Team", on: "create", phase: "before", op: "guard" },
  { type: "a2a:Team", on: "update", phase: "before", op: "guard" },
  { type: "a2a:Team", on: "delete", phase: "before", op: "guard" },
  { type: "a2a:Member", on: "create", phase: "before", op: "guard" },
  { type: "a2a:Member", on: "update", phase: "before", op: "guard" },
  { type: "a2a:Member", on: "delete", phase: "before", op: "guard" },
  { type: "a2a:Message", on: "create", phase: "before", op: "guard" },
  { type: "a2a:Delivery", on: "create", phase: "before", op: "guard" },
  { type: "a2a:Delivery", on: "update", phase: "before", op: "guard" },
  { type: "a2a:Delivery", on: "delete", phase: "before", op: "guard" },
  { type: "a2a:Attachment", on: "create", phase: "before", op: "guard" },
  { type: "a2a:Attachment", on: "content", phase: "before", op: "guard" },
  { type: "a2a:Founding", on: "create", phase: "before", op: "guard" },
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
  { on: "upgrade", op: "migrate" },
];
