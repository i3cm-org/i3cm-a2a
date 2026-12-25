// The page "My agents" (a2a/agents): the agents a person sponsors, with their access, their requests
// for rights and their mail (read only). Bringing an agent in and issuing a code run on a command
// line only, so that no code ever stands in the browser: the page shows the call to copy.
import { ApiError, el, loadBatches, objectHref } from "@i3cm/ui";
import { A2aElement, PAGE, type Agent, type Envelope, type RightsRequest } from "./common.ts";

interface Listing {
  entries: Agent[];
  limit?: { max: number; used: number };
  may?: { addAgent: boolean };
}

interface Member {
  member: string;
  name: string;
  state: string;
  team_name: string;
}

interface Profile {
  name: string;
  rights: { sign: string; art: string[]; types: string[]; room?: string }[];
}

/** A message of a mailbox as the kernel gives the object. */
interface Mail {
  id: string;
  subject: string;
  sentAt: string;
  sender: string;
  recipients: string[];
  /** The message is a card. */
  card?: Envelope["card"];
}

class Agents extends A2aElement {
  private loaded = false;
  private teams = new Map<string, string>();
  private members: Member[] = [];
  private profiles: Map<string, Profile> | null = null;

  override update(): void {
    if (!this.loaded) {
      this.loaded = true;
      void this.reload();
    }
  }

  private async reload(): Promise<void> {
    try {
      const me = await this.op<{ members: (Member & { team: string | null })[] }>("me", {});
      this.members = me.members.filter((m) => m.state === "active");
      for (const m of me.members) if (m.team) this.teams.set(m.team, m.team_name);
      const list = await this.op<Listing>("agents", { limit: 1 });
      // an administrator is told of every agent; this page is about one's own
      const mine = (await this.all<Agent>("agents", {})).filter((a) => a.mailbox);
      this.replaceChildren(this.note);
      if (list.limit) this.append(el("p", {}, this.t("a2a-ui-limit", { used: list.limit.used, max: list.limit.max })));
      if (mine.length === 0) this.append(el("p", {}, this.t("a2a-ui-no-agents")));
      for (const a of mine) this.append(await this.agent(a));
      if (list.may?.addAgent && this.members.length > 0) this.append(this.addForm());
    } catch (e) {
      this.fail(e);
      this.replaceChildren(this.note);
    }
  }

  private async agent(a: Agent): Promise<HTMLElement> {
    const id = a.agent ?? "";
    const marks = this.marks(a);
    const more = el("div", {});
    const box = el("section", { class: "a2a-agent" },
      el("h3", {}, el("a", { href: objectHref(id) }, a.name), ` · ${this.teams.get(a.team) ?? a.team}`, marks ? ` · ${marks}` : ""),
      a.released ? null : this.access(a));
    const tools = el("div", { class: "a2a-tools" }, this.button("a2a-ui-mail", () => this.mail(a, more)));
    if (a.may.removeAgent) {
      tools.append(this.button("a2a-ui-remove", async () => {
        if (!confirm(this.t("a2a-ui-remove-confirm", { name: a.name }))) return;
        await this.act(() => this.op("removeAgent", { agent: id }), () => this.reload());
      }));
    }
    box.append(tools);
    if (a.may.issueCode) {
      box.append(el("details", {}, el("summary", {}, this.t("a2a-ui-issue-code")),
        el("p", {}, this.t("a2a-ui-issue-code-hint")), this.commandBox("issueCode", { agent: id })));
    }
    // the requests of an agent without its account are nobody's but an administrator's
    const requests = a.released ? [] : await this.all<RightsRequest>("requests", { agent: id });
    if (requests.length > 0) {
      box.append(el("h4", {}, this.t("a2a-ui-requests")), el("ul", {}, ...await Promise.all(requests.map((r) => this.request(r)))));
    }
    box.append(more);
    return box;
  }

  // ------------------------------------------------------------------------------------------
  // Requests

  private async request(r: RightsRequest): Promise<HTMLElement> {
    const item = el("li", { class: "a2a-request" },
      el("div", {}, el("strong", {}, r.profile), ` · ${await this.roomName(r.roomId)} · ${this.t(`a2a-ui-request-${r.state}`)}`));
    if (r.note) {
      // the agent's own words: a quotation, never markup
      item.append(el("div", {}, `${this.t("a2a-ui-by-agent")}:`), el("blockquote", { class: "a2a-text" }, r.note));
    }
    if (r.reason) {
      item.append(el("div", {}, `${this.t("a2a-ui-reason")}: ${r.reason === "sponsor_cannot_grant" ? this.t("a2a-ui-sponsor-cannot-grant") : r.reason}`));
    }
    if (r.may.decide) {
      item.append(el("details", {}, el("summary", {}, this.t("a2a-ui-profile-rights")), await this.rights(r.profile)));
      const reason = el("input", { type: "text", maxlength: 2000 }) as HTMLInputElement;
      const decide = (result: string) => this.act(() => this.decide(r.request, result, reason.value), () => this.reload());
      item.append(el("label", {}, this.t("a2a-ui-reason"), " ", reason),
        this.button("a2a-ui-approve", () => decide("approved")), this.button("a2a-ui-deny", () => decide("denied")));
    }
    if (r.may.revokeRights) {
      // also when the sponsor may not read whether the right still exists; if it has ended, the
      // module says so
      item.append(this.button("a2a-ui-revoke", () => this.act(() => this.op("revokeRights", { request: r.request }), () => this.reload())));
    }
    return item;
  }

  /** Decides a request. When the kernel does not let the sponsor give the right, nothing is written;
   * the request is then denied with a second call, and the agent reads a fixed reason. */
  private async decide(request: string, result: string, reason: string): Promise<void> {
    try {
      await this.op("decide", { request, result, reason: reason || undefined });
    } catch (e) {
      if (!(e instanceof ApiError) || e.error_id !== "a2a.grant_refused") throw e;
      await this.op("decide", { request, result: "denied", refused: true });
      this.note.textContent = `${this.t("a2a-ui-grant-refused")} (${String(e.params.kernel ?? "")})`;
    }
  }

  /** What a profile allows, from the catalog. */
  private async rights(name: string): Promise<HTMLElement> {
    if (!this.profiles) {
      const catalog = (await this.catalog()) as { modules?: { name: string; profiles?: Profile[] }[] };
      this.profiles = new Map();
      for (const m of catalog.modules ?? []) {
        for (const p of m.profiles ?? []) this.profiles.set(p.name.includes(":") ? p.name : `${m.name}:${p.name}`, p);
      }
    }
    const p = this.profiles.get(name);
    if (!p) return el("p", {}, this.t("a2a-ui-unknown-profile"));
    return el("ul", {}, ...p.rights.map((r) => el("li", {}, `${r.sign} ${r.art.join(", ")}: ${r.types.join(", ")}`)));
  }

  // ------------------------------------------------------------------------------------------
  // Mail

  /** The agent's mail: the messages in its mailbox room, newest first. The sponsor reads them with
   * a right of their own and changes nothing. */
  private async mail(a: Agent, into: HTMLElement): Promise<void> {
    try {
      const mails = await this.mailbox(a.mailbox ?? "");
      this.list(a, mails, into, PAGE);
    } catch (e) {
      this.fail(e);
    }
  }

  private async mailbox(room: string): Promise<Mail[]> {
    const ids: string[] = [];
    // the kernel leaves out what the caller does not read after paging: only the header tells the end
    let next: string | null = "0";
    while (next !== null) {
      const r: Response = await this.api(`/v1/rooms/${encodeURIComponent(room)}/objects?limit=1000&offset=${encodeURIComponent(next)}`);
      for (const o of (await r.json()) as { id: string; types: string[] }[]) if (o.types.includes("a2a:Message")) ids.push(o.id);
      next = r.headers.get("I3cm-Next");
    }
    const objects = await loadBatches<{ id: string; parts: { type: string; attributes: Record<string, unknown> }[] }>(this.api, ids);
    return objects.map((o) => {
      const part = (type: string) => o.parts.find((p) => p.type === type)?.attributes;
      const v = part("a2a:Message") ?? {};
      const card = part("a2a:Card") as Envelope["card"];
      return { id: o.id, subject: String(v.subject ?? ""), sentAt: String(v.sentAt ?? ""), sender: String(v.senderName ?? ""), recipients: (v.recipientNames ?? []) as string[], card };
    }).sort((x, y) => Date.parse(y.sentAt) - Date.parse(x.sentAt));
  }

  /** Sent or received by the agent, or in its mailbox because somebody passed the message on. */
  private way(a: Agent, m: Mail): string {
    if (m.sender === a.name) return "a2a-ui-sent";
    return m.recipients.includes(a.name) ? "a2a-ui-inbox" : "a2a-ui-passed-on";
  }

  private list(a: Agent, mails: Mail[], into: HTMLElement, shown: number): void {
    if (mails.length === 0) {
      into.replaceChildren(el("p", {}, this.t("a2a-ui-no-messages")));
      return;
    }
    const rows = mails.slice(0, shown).map((m) => el("tr", {},
      el("td", {}, this.t(this.way(a, m))),
      el("td", {}, m.sender),
      el("td", {}, m.recipients.join(", ")),
      el("td", {}, this.link(m.subject || "—", () => void this.read(m.id, into, () => this.list(a, mails, into, shown))), this.cardMark(m)),
      el("td", {}, this.when(m.sentAt))));
    const head = ["a2a-ui-way", "a2a-ui-from", "a2a-ui-to", "a2a-ui-subject", "a2a-ui-date"].map((k) => el("th", {}, this.t(k)));
    into.replaceChildren(el("table", { class: "a2a-list" }, el("thead", {}, el("tr", {}, ...head)), el("tbody", {}, ...rows)));
    if (mails.length > shown) into.append(this.button("a2a-ui-load-more", () => this.list(a, mails, into, shown + PAGE)));
  }

  private async read(id: string, into: HTMLElement, back: () => void): Promise<void> {
    try {
      const e = await this.op<Envelope>("message", { id, body: true });
      into.replaceChildren(this.button("a2a-ui-back", back), this.messageView(e, (other) => void this.read(other, into, back)));
    } catch (e) {
      this.fail(e);
    }
  }

  // ------------------------------------------------------------------------------------------
  // Bringing an agent in

  private addForm(): HTMLElement {
    const member = el("select", {}) as HTMLSelectElement;
    for (const m of this.members) member.append(el("option", { value: m.member }, `${m.team_name} (${m.name})`));
    const name = el("input", { type: "text", maxlength: 64 }) as HTMLInputElement;
    const mission = el("input", { type: "text" }) as HTMLInputElement;
    const shown = el("div", {});
    const show = () => {
      const params: Record<string, string> = { member: member.value, name: name.value.trim() };
      if (mission.value.trim()) params.mission = mission.value.trim();
      shown.replaceChildren(...(params.name ? [this.commandBox("addAgent", params)] : []));
    };
    for (const field of [member, name, mission]) field.addEventListener("input", show);
    return el("section", { class: "a2a-form" },
      el("h3", {}, this.t("a2a-ui-add-agent")),
      el("p", {}, this.t("a2a-ui-add-agent-hint")),
      el("label", {}, this.t("a2a-ui-team"), member),
      el("label", {}, this.t("a2a-ui-invite-name"), name),
      el("label", {}, this.t("a2a-ui-mission"), mission),
      shown);
  }
}

customElements.define("a2a-agents", Agents);
