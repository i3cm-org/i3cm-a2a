import { ns, indexed, unique, identifying, texts, hasContent, partOf, inheritsRights, autoFreeze, notClonable, requires, Ref, DateTime, Enum, Int } from "@i3cm/lib";
import { Account, AgentAccount } from "@i3cm/base";

/** A team: members that write to each other. Member names are unique per team. */
@ns("a2a") @notClonable
export class Team {
  @indexed name!: string;
  /** Normalised name (lower case), unique in the tenant. Set by the module. */
  @unique key!: string;
}

/** An identity "agent in team": one name in one team, bound to one account of the base.
 * An agent account is an active member of at most one team; a person account may be member of
 * several. Invited members join or decline themselves, and members leave; only an agent with a
 * sponsor is removed. Only a member that has left may be without its account.
 * A member lies in its team's room and in its own mailbox room. */
@ns("a2a") @notClonable
export class Member {
  @indexed name!: string;
  /** `<team key>/<name key>`, unique in the tenant. Set by the module. A name stays taken for good, also
   * when somebody deletes the member past the hooks of the module. */
  @unique @identifying key!: string;
  /** `invited` until the account joins, `active` while it takes part, `left` afterwards. */
  @indexed state!: Enum<"invited" | "active" | "left">;
  /** Unique in the tenant: `agent:<account>` for the active member of an agent account (so a
   * second one is refused even when two calls race), else derived from the member. */
  @unique slot!: string;
  /** What the member was invited for; set by whoever invited it and not changed afterwards. */
  mission?: string;
  /** What the member says it actually does; kept by the member itself. */
  selfImage?: string;
  /** Name of the team, set by the module: invited and former members do not read the team. */
  teamName!: string;
  team!: Ref<Team, "members">;
  /** The account behind the member. Gone once the account was released or deleted. */
  account?: Ref<Account, "a2aMembers">;
}

/** A message: envelope as attributes and references, body as the text `a2a:body`.
 * It exists once and lies in the mailbox of its sender and of each recipient; each recipient has a
 * delivery pointing at it. Written only by the module, and frozen with its body and attachments at
 * the end of the order that sends it. */
@ns("a2a") @notClonable @autoFreeze @texts("body:text/markdown")
export class Message {
  @indexed subject!: string;
  sentAt!: DateTime;
  /** Name of the sender in its team, as it stood when the message was sent. */
  senderName!: string;
  /** What kind of account sent the message, as the module checked it when sending. Messages from before
   * 0.6 do not have it. */
  senderKind?: Enum<"person" | "agent">;
  /** Names of the recipients as resolved when sending (an empty list meant everybody else). */
  recipientNames!: string[];
  /** Bytes of the body. */
  bodySize!: Int;
  /** Bytes of the body plus the file attachments (references count 0). */
  totalSize!: Int;
  team!: Ref<Team, "messages">;
  sender!: Ref<Member, "sent">;
  /** Version 0.1 only: the sender's account. No longer written; the upgrade to 0.2 ends these
   * links, and a later version drops the reference. */
  senderAccount?: Ref<Account, "a2aSent">;
  /** The message this one answers. */
  inReplyTo?: Ref<Message, "replies", "0..n">;
  /** A card only: the earlier card this one replaces or withdraws. */
  replaces?: Ref<Message, "replacedBy", "0..1">;
}

/** Makes a message a card: structured questions, or a piece of information, for one person.
 * Created together with its message and frozen with it. Whether its questions are answered and
 * whether it is replaced say the ends `answers` and `replacedBy`; no attribute repeats it. */
@ns("a2a") @notClonable @requires(Message)
export class Card {
  /** The sender's own reference, such as "ANG-12". Not unique. */
  @indexed key!: string;
  @indexed kind!: Enum<"question" | "info">;
  /** Topics or modules, to sort by. */
  topics!: string[];
  /** Weight, 0 to 100. */
  @indexed rank!: Int;
  /** What stands still while the card is unanswered. */
  blocks?: string;
  /** Who checked the card before it was sent: the sender's own words, unchecked. */
  reviewedBy?: string;
  /** Id of the document the card is about, as text: the reader opens it with their own rights. */
  documentId?: string;
  /** Members who get the answers as well. */
  copyTo!: Ref<Member, "cardCopies">[];
}

/** One question of a card: a part of its message, frozen with it. */
@ns("a2a") @notClonable
export class CardQuestion {
  /** "1", "2", … or the sender's own short key; unique within the card. */
  key!: string;
  /** Position in the card, from 0. */
  position!: Int;
  question!: string;
  background!: string;
  /** A concrete case. */
  example!: string;
  options!: string[];
  /** One of the options, word for word. */
  recommendation!: string;
  @partOf @inheritsRights message!: Ref<Message, "questions">;
}

/** The answer to one question: a part of the answering message, frozen with it. */
@ns("a2a") @notClonable
export class Answer {
  /** One of the question's options, word for word. */
  choice?: string;
  /** The person's own words. */
  text?: string;
  @partOf @inheritsRights message!: Ref<Message, "answers">;
  question!: Ref<CardQuestion, "answers">;
}

/** One entry in a recipient's inbox; it lies in the recipient's mailbox. Only the recipient reads
 * it. Not frozen: its state changes when it is handled. The delivery of a card carries a
 * `tasks:Task` while a question is open and the recipient has not left. */
@ns("a2a") @notClonable
export class Delivery {
  @indexed state!: Enum<"open" | "handled">;
  handledAt?: DateTime;
  message!: Ref<Message, "deliveries">;
  recipient!: Ref<Member, "deliveries">;
  /** Version 0.1 only: the recipient's account. No longer written; the upgrade to 0.2 ends these
   * links, and a later version drops the reference. */
  account?: Ref<Account, "a2aDeliveries">;
}

/** An entry of a message's attachment list: a file (the object's content) or a reference to
 * another message (`ref`). A part of its message: it lies where the message lies, is read with the
 * rights the reader has on the message and is frozen with it. */
@ns("a2a") @notClonable @hasContent()
export class Attachment {
  /** File name, or the label under which the body refers to the referenced message. */
  name!: string;
  /** Position in the attachment list, from 0. */
  position!: Int;
  /** Bytes: of the file, or the total size of the referenced message when it was sent. */
  size?: Int;
  /** A part of its message: every right on the message reaches it, as in 0.1 (declared, so that the
   * upgrade does not widen it). */
  @partOf @inheritsRights message!: Ref<Message, "attachments">;
  ref?: Ref<Message, "referencedBy">;
}

/** Marker type: `create` on it (profile `a2a:founder`) means "may start a team". No object of it
 * ever exists; its creation is refused for everybody. */
@ns("a2a") @notClonable
export class Founding {}

/** Marker type: `create` on it (profile `a2a:agentHost`) means "may bring an agent into a team". No
 * object of it ever exists; its creation is refused for everybody. */
@ns("a2a") @notClonable
export class Hosting {}

/** An agent a person brought into a team: ties the member to the agent account the module made for
 * it. It keeps no state of its own: it is removed when its member has left, and whether its account
 * is switched off and who sponsors it says the kernel. It lies in a room of its own below
 * `a2a/agents`, together with its account and its requests. */
@ns("a2a") @notClonable
export class Agent {
  member!: Ref<Member, "agent", "0..1">;
  /** Gone once the account of the removed agent was released or deleted. */
  account?: Ref<AgentAccount, "a2aAgent", "0..1">;
}

/** A request of an agent for a profile at a room. It is open while it carries `tasks:Task` and
 * decided once it carries `a2a:Decision`; the module sees to it that it carries exactly one. */
@ns("a2a") @notClonable
export class RightsRequest {
  /** `<module>:<name>`; whether the profile exists shows when the sponsor approves. */
  profile!: string;
  /** Id of the room, as text: the agent need not be able to read the room. */
  roomId!: string;
  /** Why the agent asks, in its own words: at most 2,000 characters, no control or invisible ones. */
  note?: string;
  agent!: Ref<Agent, "requests">;
}

/** The decision on a request: attached once and never changed. Whether the right still exists says
 * the assignment alone. */
@ns("a2a") @notClonable @requires(RightsRequest)
export class Decision {
  @indexed result!: Enum<"approved" | "denied" | "withdrawn">;
  decidedAt!: DateTime;
  /** The sponsor's words for the agent, or `sponsor_cannot_grant`. */
  reason?: string;
  /** The assignment an approval gave: its id as text, because the assignment may end. */
  assignmentId?: string;
}
