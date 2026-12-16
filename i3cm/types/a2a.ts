import { ns, indexed, unique, texts, hasContent, partOf, inheritsRights, autoFreeze, Ref, DateTime, Enum, Int } from "@i3cm/lib";
import { Account } from "@i3cm/base";

/** A team: members that write to each other. Member names are unique per team. */
@ns("a2a")
export class Team {
  @indexed name!: string;
  /** Normalised name (lower case), unique in the tenant. Set by the module. */
  @unique key!: string;
}

/** An identity "agent in team": one name in one team, bound to one account of the base.
 * An agent account is an active member of at most one team; a person account may be member of
 * several. Invited members join or decline themselves; nobody is removed, members leave.
 * A member lies in its team's room and in its own mailbox room. */
@ns("a2a")
export class Member {
  @indexed name!: string;
  /** `<team key>/<name key>`, unique in the tenant. Set by the module. */
  @unique key!: string;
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
  account!: Ref<Account, "a2aMembers">;
}

/** A message: envelope as attributes and references, body as the text `a2a:body`.
 * It exists once and lies in the mailbox of its sender and of each recipient; each recipient has a
 * delivery pointing at it. Written only by the module, and frozen with its body and attachments at
 * the end of the order that sends it. */
@ns("a2a") @autoFreeze @texts("body:text/markdown")
export class Message {
  @indexed subject!: string;
  sentAt!: DateTime;
  /** Name of the sender in its team, as it stood when the message was sent. */
  senderName!: string;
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
}

/** One entry in a recipient's inbox; it lies in the recipient's mailbox. Only the recipient reads
 * it. Not frozen: its state changes when it is handled. */
@ns("a2a")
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
@ns("a2a") @hasContent()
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
@ns("a2a")
export class Founding {}
