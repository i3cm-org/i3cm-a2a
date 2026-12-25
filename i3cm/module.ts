import type { ProfileDef, OperationDef, HookDef, CarrierDef, FilterDef, PageDef } from "@i3cm/lib";

export const module = { name: "a2a", requires: ["base", "tasks"], version: "0.6.1", minKernel: "0.13.0-alpha.3" };

/** The module's own rooms. Below `a2a` the module's carrier creates, at run time, one room per team
 * and below each team room one room per member (its mailbox); below `a2a/agents` one room per agent,
 * with its account and its requests. Rights act at these rooms: nothing of the module carries a
 * condition. */
export const rooms: string[] = ["a2a", "a2a/agents"];

/** Profiles. `assign` says who a profile is meant for: `person` is assigned to people by hand,
 * `account` to carriers, `data` arises from data (the module's code assigns it). The data profiles
 * name the room `a2a`; the module assigns them by name at a team room, a mailbox room or an agent's
 * room, where every right of the profile acts at that room. No user profile carries
 * `grant`, `place`, `remove`, `write`, `delete`, `freeze` or a block: users change nothing
 * directly, everything goes through the module's operations. */
export const profiles: ProfileDef[] = [
  /** Assigned at a team room to the team's group: the active members read the team and its
   * members. Messages are not named, so this profile reaches no mailbox content. */
  { name: "teamReader", assign: "data", rights: [
    { sign: "+", art: ["read"], types: ["a2a:Team", "a2a:Member"], room: "a2a" },
  ] },
  /** Assigned at a mailbox room to the member's account: the account reads its member, the
   * messages it sent or received with their attachments, questions and answers, its own deliveries
   * and the task of a card at them. It is the role of that task. Only `read`: a card is answered
   * with `answer` or `send`. */
  { name: "mailbox", assign: "data", rights: [
    { sign: "+", art: ["read"], types: ["a2a:Member", "a2a:Message", "a2a:Delivery", "a2a:Attachment", "a2a:Card", "a2a:CardQuestion", "a2a:Answer", "tasks:Task"], room: "a2a" },
  ] },
  /** Assigned to people (or a group of people) by a tenant administrator: may start a team.
   * No object of `a2a:Founding` ever exists; `create` on it is only asked. */
  { name: "founder", assign: "person", rights: [
    { sign: "+", art: ["create"], types: ["a2a:Founding"], room: "a2a" },
  ] },
  /** Assigned to people (or a group of people) by a tenant administrator: may bring agents into
   * their teams. No object of `a2a:Hosting` ever exists; `create` on it is only asked. */
  { name: "agentHost", assign: "person", rights: [
    { sign: "+", art: ["create"], types: ["a2a:Hosting"], room: "a2a" },
  ] },
  /** Assigned at an agent's room to its sponsor, and the role of the task an open request carries:
   * the sponsor sees the agent, its account, its requests and their tasks. Only `read`: a request
   * is decided with `decide`. */
  { name: "sponsor", assign: "data", rights: [
    { sign: "+", art: ["read"], types: ["a2a:Agent", "a2a:RightsRequest", "a2a:Decision", "tasks:Task", "base:AgentAccount"], room: "a2a" },
  ] },
  /** Assigned at an agent's room to the agent's account: the agent reads its requests and how they
   * were decided. */
  { name: "agentSelf", assign: "data", rights: [
    { sign: "+", art: ["read"], types: ["a2a:Agent", "a2a:RightsRequest", "a2a:Decision"], room: "a2a" },
  ] },
  /** Assigned at an agent's mailbox to its sponsor, who reads along. Deliveries and their
   * tasks are not named, so the agent's mail is not in the sponsor's inbox. */
  { name: "sponsorReader", assign: "data", rights: [
    { sign: "+", art: ["read"], types: ["a2a:Message", "a2a:Attachment", "a2a:Card", "a2a:CardQuestion", "a2a:Answer"], room: "a2a" },
  ] },
  /** The module's own account: builds the rooms of teams, mailboxes and agents, groups and
   * assignments, writes and freezes the module's objects, puts the task on a request or a card and
   * takes it off, reads accounts to bind members. `grant` on memberships is what the kernel asks for to
   * create and to delete one. It assigns only profiles whose rights it holds itself; that is why it
   * reads tasks and agent accounts in the room `a2a`. */
  { name: "system", assign: "account", selfService: "Only the module's own account holds it: it binds members to accounts and messages to mailboxes inside the module's operations, which check who asks.", rights: [
    { sign: "+", art: ["read", "write", "create", "place", "remove", "freeze"], types: ["a2a:Team", "a2a:Member", "a2a:Message", "a2a:Delivery", "a2a:Attachment", "a2a:Card", "a2a:CardQuestion", "a2a:Answer", "a2a:Founding", "a2a:Agent", "a2a:RightsRequest", "a2a:Decision", "a2a:Hosting"], room: "a2a" },
    { sign: "+", art: ["read", "create", "place", "remove"], types: ["base:Room"], room: "a2a" },
    { sign: "+", art: ["read", "create", "grant"], types: ["base:Group"], room: "a2a" },
    { sign: "+", art: ["read", "grant"], types: ["base:GroupMembership"], room: "a2a" },
    { sign: "+", art: ["read", "grant"], types: ["base:Assignment"], room: "a2a" },
    { sign: "+", art: ["read", "create", "write", "delete"], types: ["tasks:Task"], room: "a2a" },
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
  /** Agents of a person. Those with `humanOnly` run only when a person calls them; those with
   * `secretResult` answer a code that is kept nowhere. */
  { name: "addAgent", impersonates: ["system"], humanOnly: true, secretResult: true },
  { name: "issueCode", impersonates: ["system"], humanOnly: true, secretResult: true },
  { name: "removeAgent", impersonates: ["system"], humanOnly: true },
  { name: "transferSponsor", impersonates: ["system"], humanOnly: true },
  /** Ends every reference of the module to a switched-off account, for a tenant administrator, so that
   * the kernel can delete it. It cannot be undone. */
  { name: "releaseAccount", impersonates: ["system"], humanOnly: true },
  /** Requests of an agent for rights, and their decision by its sponsor. */
  { name: "requestRights", impersonates: ["system"] },
  { name: "withdraw", impersonates: ["system"] },
  { name: "decide", impersonates: ["system"], humanOnly: true },
  { name: "revokeRights", impersonates: ["system"], humanOnly: true },
  /** Cards: questions to one person, or information. Only a person answers one with `answer`. */
  { name: "sendCard", impersonates: ["system"] },
  { name: "withdrawCard", impersonates: ["system"] },
  { name: "answer", impersonates: ["system"], humanOnly: true },
  /** Data sources. Those with the carrier check first what the caller may see. */
  { name: "me", dataSource: true },
  { name: "peers", impersonates: ["system"], dataSource: true },
  { name: "inbox", dataSource: true },
  { name: "outbox", dataSource: true },
  { name: "message", dataSource: true },
  { name: "agents", impersonates: ["system"], dataSource: true },
  { name: "requests", impersonates: ["system"], dataSource: true },
  { name: "cards", impersonates: ["system"], dataSource: true },
  { name: "card", impersonates: ["system"], dataSource: true },
  /** Hook handler: refuses every write to the module's objects not made by its carrier. */
  { name: "guard", impersonates: ["system"], hookOnly: true },
  /** Transaction hook: checks at the end of an order that members, agents, requests, messages and
   * cards fit together. */
  { name: "check", impersonates: ["system"], hookOnly: true },
  /** Upgrade hook: moves the data of version 0.1 into team and mailbox rooms, in sections. */
  { name: "migrate", impersonates: ["system"], hookOnly: true },
];

/** `inbox`: deliveries not yet handled. Subscribers get events only for deliveries they may read,
 * that is those in their own mailboxes: `GET /v1/filters/a2a:inbox/events`. `decisions`: requests
 * the sponsor decided, for the agent that waits. `released` serves the module itself: agents without an
 * account. `unbound` serves administrators: members that have not left and have none. Only a named filter may ask for a reference that
 * is not there; everybody sees through them what they read anyway. */
export const filters: Record<string, FilterDef> = {
  inbox: { type: "a2a:Delivery", where: "state = 'open'" },
  decisions: { type: "a2a:Decision", where: "result in ('approved', 'denied')" },
  unbound: { type: "a2a:Member", where: "state != 'left' and account.empty()" },
  released: { type: "a2a:Agent", where: "account.empty()" },
};

/** Pages of the module, per level; within a level they appear in the order declared here. */
export const pages: PageDef[] = [
  { name: "main", level: "work", title: "Mailbox and teams", titleKey: "a2a-page-main", icon: "mailbox.svg",
    requires: { profiles: ["a2a:mailbox", "a2a:teamReader", "a2a:founder"] } },
  { name: "agents", level: "work", title: "My agents", titleKey: "a2a-page-agents", icon: "agents.svg",
    requires: { profiles: ["a2a:sponsor", "a2a:agentHost"] } },
  { name: "accounts", level: "moduleadmin", title: "Agent accounts", titleKey: "a2a-page-accounts",
    requires: { tenantAdmin: true } },
];

/** Every write to the module's objects that its carrier does not make is refused (`guard`), also one
 * by a tenant administrator through the REST API. A sent message is frozen (`@autoFreeze`), so its
 * updates and texts are refused by the kernel itself; its deletion is not, because the kernel deletes
 * a frozen object as a whole. Nobody else attaches a type to an
 * agent or a request or takes one off, whichever module it belongs to; a decision stands, also for
 * the carrier. Nor does anybody attach anything to a delivery, or freeze a delivery or a member: a
 * card could not be answered any more. Nobody freezes a team, an agent or a request either: a frozen agent
 * would keep its account for good, and yet not protect it. What another module put on the delivery of an ordinary message
 * before may be taken off. What `tasks` itself keeps at a task, its mark `tasks:Open`, passes. The task
 * of a request or a card stays open to others at its own attributes and ends: the escalation of the
 * tasks module writes there. Placing, removing and moving run no hook (see the documentation).
 *
 * `check` runs at the end of every order that changed such an object, whoever wrote it, and
 * refuses the whole order when the objects do not fit together. That nobody deletes an account a member or an
 * agent still points at is the kernel's own rule (`object.referenced`). */
export const hooks: HookDef[] = [
  { type: "a2a:Team", on: "create", phase: "before", op: "guard" },
  { type: "a2a:Team", on: "update", phase: "before", op: "guard" },
  { type: "a2a:Team", on: "delete", phase: "before", op: "guard" },
  { type: "a2a:Team", on: "freeze", phase: "before", op: "guard" },
  { type: "a2a:Member", on: "create", phase: "before", op: "guard" },
  { type: "a2a:Member", on: "update", phase: "before", op: "guard" },
  { type: "a2a:Member", on: "delete", phase: "before", op: "guard" },
  { type: "a2a:Message", on: "create", phase: "before", op: "guard" },
  { type: "a2a:Message", on: "delete", phase: "before", op: "guard" },
  { type: "a2a:Delivery", on: "create", phase: "before", op: "guard" },
  { type: "a2a:Delivery", on: "update", phase: "before", op: "guard" },
  { type: "a2a:Delivery", on: "delete", phase: "before", op: "guard" },
  { type: "a2a:Attachment", on: "create", phase: "before", op: "guard" },
  { type: "a2a:Attachment", on: "content", phase: "before", op: "guard" },
  { type: "a2a:Attachment", on: "delete", phase: "before", op: "guard" },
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
  { type: "a2a:Hosting", on: "create", phase: "before", op: "guard" },
  { type: "a2a:Card", on: "create", phase: "before", op: "guard" },
  { type: "a2a:Card", on: "update", phase: "before", op: "guard" },
  { type: "a2a:Card", on: "delete", phase: "before", op: "guard" },
  { type: "a2a:Card", on: "link", end: "copyTo", phase: "before", op: "guard" },
  { type: "a2a:Card", on: "unlink", end: "copyTo", phase: "before", op: "guard" },
  { type: "a2a:CardQuestion", on: "create", phase: "before", op: "guard" },
  { type: "a2a:CardQuestion", on: "update", phase: "before", op: "guard" },
  { type: "a2a:CardQuestion", on: "delete", phase: "before", op: "guard" },
  { type: "a2a:CardQuestion", on: "link", end: "message", phase: "before", op: "guard" },
  { type: "a2a:CardQuestion", on: "unlink", end: "message", phase: "before", op: "guard" },
  { type: "a2a:Answer", on: "create", phase: "before", op: "guard" },
  { type: "a2a:Answer", on: "update", phase: "before", op: "guard" },
  { type: "a2a:Answer", on: "delete", phase: "before", op: "guard" },
  { type: "a2a:Answer", on: "link", end: "message", phase: "before", op: "guard" },
  { type: "a2a:Answer", on: "unlink", end: "message", phase: "before", op: "guard" },
  { type: "a2a:Answer", on: "link", end: "question", phase: "before", op: "guard" },
  { type: "a2a:Answer", on: "unlink", end: "question", phase: "before", op: "guard" },
  { type: "a2a:Message", on: "link", end: "replaces", phase: "before", op: "guard" },
  { type: "a2a:Message", on: "unlink", end: "replaces", phase: "before", op: "guard" },
  { type: "a2a:Delivery", on: "attach", phase: "before", op: "guard" },
  { type: "a2a:Delivery", on: "detach", phase: "before", op: "guard" },
  { type: "a2a:Delivery", on: "freeze", phase: "before", op: "guard" },
  { type: "a2a:Member", on: "freeze", phase: "before", op: "guard" },
  { type: "a2a:Agent", on: "create", phase: "before", op: "guard" },
  { type: "a2a:Agent", on: "update", phase: "before", op: "guard" },
  { type: "a2a:Agent", on: "delete", phase: "before", op: "guard" },
  { type: "a2a:Agent", on: "attach", phase: "before", op: "guard" },
  { type: "a2a:Agent", on: "detach", phase: "before", op: "guard" },
  { type: "a2a:Agent", on: "freeze", phase: "before", op: "guard" },
  { type: "a2a:Agent", on: "link", end: "member", phase: "before", op: "guard" },
  { type: "a2a:Agent", on: "unlink", end: "member", phase: "before", op: "guard" },
  { type: "a2a:Agent", on: "link", end: "account", phase: "before", op: "guard" },
  { type: "a2a:Agent", on: "unlink", end: "account", phase: "before", op: "guard" },
  { type: "a2a:RightsRequest", on: "create", phase: "before", op: "guard" },
  { type: "a2a:RightsRequest", on: "update", phase: "before", op: "guard" },
  { type: "a2a:RightsRequest", on: "delete", phase: "before", op: "guard" },
  { type: "a2a:RightsRequest", on: "attach", phase: "before", op: "guard" },
  { type: "a2a:RightsRequest", on: "detach", phase: "before", op: "guard" },
  { type: "a2a:RightsRequest", on: "freeze", phase: "before", op: "guard" },
  { type: "a2a:RightsRequest", on: "link", end: "agent", phase: "before", op: "guard" },
  { type: "a2a:RightsRequest", on: "unlink", end: "agent", phase: "before", op: "guard" },
  { type: "a2a:Decision", on: "create", phase: "before", op: "guard" },
  { type: "a2a:Decision", on: "update", phase: "before", op: "guard" },
  { type: "a2a:Decision", on: "delete", phase: "before", op: "guard" },
  { type: "a2a:Member", on: ["update", "unlink"], phase: "transaction", op: "check" },
  { type: "a2a:Agent", on: ["create", "link", "unlink"], phase: "transaction", op: "check" },
  { type: "a2a:RightsRequest", on: ["create", "attach", "detach", "link", "unlink"], phase: "transaction", op: "check" },
  { type: "a2a:Message", on: ["create"], phase: "transaction", op: "check" },
  { type: "a2a:Answer", on: ["create"], phase: "transaction", op: "check" },
  { type: "a2a:Delivery", on: ["attach", "detach"], phase: "transaction", op: "check" },
  { on: "upgrade", op: "migrate" },
];
