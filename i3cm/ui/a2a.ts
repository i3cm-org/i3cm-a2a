// The page "Mailbox and teams" (a2a/main): inbox and sent messages of one member, reading and
// writing messages, threads over `inReplyTo`, marking handled; the teams of the account with their
// members, invite, join, leave, and starting a team for founders. Everything goes through the
// module's operations; the server checks every call. Texts of others are shown as text, never as
// markup.
//
// The entry of the module's browser code: it also loads the pages "My agents" and "Agent accounts".
import { ApiError, el, objectHref, pageHref } from "@i3cm/ui";
import { A2aElement, PAGE, type Envelope } from "./common.ts";
import "./agents.ts";
import "./accounts.ts";

interface Member {
  member: string;
  name: string;
  state: string;
  team: string | null;
  team_name: string;
  mission: string | null;
}

/** Another member of the team. An agent somebody brought in names who sponsors it: that person reads
 * its mail. */
interface Peer {
  name: string;
  state: string;
  mission: string | null;
  agent?: boolean;
  sponsor?: { name: string } | null;
}

type View = "inbox" | "sent" | "teams";

class Mailbox extends A2aElement {
  private members: Member[] = [];
  private mayFound = false;
  private current: string | null = null;
  private view: View = "inbox";
  private openOnly = false;
  private shown = PAGE;
  private loaded = false;

  override update(): void {
    if (!this.loaded) {
      this.loaded = true;
      void this.reload();
    }
  }

  private async reload(): Promise<void> {
    try {
      const me = await this.op<{ members: Member[]; may?: { createTeam?: boolean } }>("me", {});
      this.members = me.members;
      this.mayFound = me.may?.createTeam === true;
      if (!this.current || !this.members.some((m) => m.member === this.current)) {
        const active = this.members.find((m) => m.state === "active");
        this.current = (active ?? this.members[0])?.member ?? null;
      }
      await this.render();
    } catch (e) {
      this.fail(e);
      this.replaceChildren(this.note);
    }
  }

  private memberState(state: string): string {
    return this.t(`a2a-Member-state-${state}`);
  }

  private me(): Member | undefined {
    return this.members.find((m) => m.member === this.current);
  }

  private tab(view: View, key: string): HTMLElement {
    return el("button", {
      type: "button",
      class: view === this.view ? "a2a-tab a2a-tab-on" : "a2a-tab",
      "aria-pressed": view === this.view ? "true" : "false",
      onclick: () => {
        this.view = view;
        this.shown = PAGE;
        this.note.replaceChildren();
        void this.render();
      },
    }, this.t(key));
  }

  private async render(): Promise<void> {
    const select = el("select", {
      "aria-label": this.t("a2a-ui-member-as"),
      onchange: (ev: Event) => {
        this.current = (ev.target as HTMLSelectElement).value;
        void this.render();
      },
    });
    for (const m of this.members) {
      const o = el("option", { value: m.member }, `${m.name} · ${m.team_name} (${this.memberState(m.state)})`) as HTMLOptionElement;
      o.selected = m.member === this.current;
      select.append(o);
    }
    const head = el("div", { class: "a2a-head" },
      el("label", {}, this.t("a2a-ui-member-as"), " ", select),
      this.tab("inbox", "a2a-ui-inbox"), this.tab("sent", "a2a-ui-sent"), this.tab("teams", "a2a-ui-teams"));
    const body = el("div", { class: "a2a-body" });
    this.replaceChildren(head, this.note, body);
    try {
      if (this.view === "teams") {
        await this.teams(body);
      } else if (this.current) {
        await this.messages(body);
      } else {
        body.append(el("p", {}, this.t("a2a-ui-no-teams")));
      }
    } catch (e) {
      this.fail(e);
    }
  }

  // ------------------------------------------------------------------------------------------
  // Messages

  private async messages(body: HTMLElement): Promise<void> {
    const m = this.me();
    if (!m) return;
    const inbox = this.view === "inbox";
    const params: Record<string, unknown> = { member: m.member, offset: 0, limit: this.shown };
    if (inbox && this.openOnly) params.state = "open";
    const out = await this.op<{ entries: Envelope[] }>(inbox ? "inbox" : "outbox", params);
    const tools = el("div", { class: "a2a-tools" });
    if (inbox) {
      const box = el("input", {
        type: "checkbox",
        onchange: (ev: Event) => {
          this.openOnly = (ev.target as HTMLInputElement).checked;
          void this.render();
        },
      }) as HTMLInputElement;
      box.checked = this.openOnly;
      tools.append(el("label", {}, box, " ", this.t("a2a-ui-open-only")));
    }
    if (m.state === "active") {
      tools.append(el("button", { type: "button", onclick: () => this.compose(body, null) }, this.t("a2a-ui-compose")));
    }
    body.append(tools);
    if (out.entries.length === 0) {
      body.append(el("p", {}, this.t("a2a-ui-no-messages")));
      return;
    }
    const list = el("table", { class: "a2a-list" },
      el("thead", {}, el("tr", {},
        el("th", {}, this.t(inbox ? "a2a-ui-from" : "a2a-ui-to")),
        el("th", {}, this.t("a2a-ui-subject")),
        el("th", {}, this.t("a2a-ui-date")),
        inbox ? el("th", {}, this.t("a2a-ui-state")) : null)));
    const rows = el("tbody", {});
    for (const e of out.entries) {
      const who = inbox ? e.sender_name : e.recipients.map((r) => r.name).join(", ");
      rows.append(el("tr", { class: e.state === "open" ? "a2a-open" : "" },
        el("td", {}, who),
        el("td", {}, el("a", { href: "#", onclick: (ev: Event) => { ev.preventDefault(); void this.read(body, e.message_id); } }, e.subject || "—"), this.cardMark(e)),
        el("td", {}, new Date(e.sent_at).toLocaleString(this.lang)),
        inbox ? el("td", {}, e.state ? this.t(`a2a-Delivery-state-${e.state}`) : "") : null));
    }
    list.append(rows);
    body.append(list);
    if (out.entries.length >= this.shown) {
      body.append(el("button", { type: "button", onclick: () => { this.shown += PAGE; void this.render(); } }, this.t("a2a-ui-load-more")));
    }
  }

  /** One message with its body, attachments and thread (the messages it answers). */
  private async read(body: HTMLElement, id: string): Promise<void> {
    try {
      const e = await this.op<Envelope>("message", { id, body: true });
      const m = this.me();
      const view = this.messageView(e, (mid) => void this.read(body, mid));
      const actions = el("div", { class: "a2a-tools" });
      if (m && m.state === "active") {
        actions.append(el("button", { type: "button", onclick: () => this.compose(body, e) }, this.t("a2a-ui-reply")));
      }
      if (m && this.view === "inbox") {
        actions.append(el("button", {
          type: "button",
          onclick: async () => {
            try {
              await this.op("markHandled", { member: m.member, id: e.message_id });
              this.changed();
              await this.render();
            } catch (err) {
              this.fail(err);
            }
          },
        }, this.t("a2a-ui-handled")));
      }
      view.append(actions);
      // the thread: earlier messages this one answers, as far as the reader may read them
      const thread = el("ol", { class: "a2a-thread" });
      let prev = e.in_reply_to;
      for (let i = 0; prev && i < 20; i++) {
        try {
          const p = await this.op<Envelope>("message", { id: prev });
          const pid = p.message_id;
          thread.append(el("li", {}, el("a", { href: "#", onclick: (ev: Event) => { ev.preventDefault(); void this.read(body, pid); } }, p.subject || "—"), ` — ${p.sender_name}`));
          prev = p.in_reply_to;
        } catch {
          break;
        }
      }
      if (thread.childElementCount > 0) view.append(el("h4", {}, this.t("a2a-ui-thread")), thread);
      body.replaceChildren(view);
    } catch (err) {
      this.fail(err);
    }
  }

  /** Who reads along with an agent, or an empty text for anybody else. */
  private readsAlong(p: Peer): string {
    if (!p.agent) return "";
    return p.sponsor ? this.t("a2a-ui-reads-along", { name: p.sponsor.name }) : this.t("a2a-ui-no-sponsor");
  }

  private names(given: string): string[] {
    return given.split(",").map((s) => s.trim()).filter((s) => s.length > 0);
  }

  private compose(body: HTMLElement, answer: Envelope | null): void {
    const m = this.me();
    if (!m) return;
    this.note.replaceChildren();
    // to a card with questions one either answers all that are open, or only asks back; whom that
    // reaches says the module, unless recipients are named
    const asked = answer?.card?.kind === "question" && answer.recipients.some((r) => r.name === m.name);
    const query = el("input", { type: "checkbox" }) as HTMLInputElement;
    // an empty field does not reach everybody else when a card is answered: until it is known whom, no
    // word of that
    const toLabel = el("span", {}, this.t(asked ? "a2a-ui-recipients-plain" : "a2a-ui-recipients"));
    const to = el("input", { type: "text", value: answer && !asked ? answer.sender_name : "" }) as HTMLInputElement;
    const subject = el("input", { type: "text", value: answer ? `Re: ${answer.subject}` : "" }) as HTMLInputElement;
    const text = el("textarea", { rows: 12 }) as HTMLTextAreaElement;
    // everybody who reads what is written here: the sponsors of the agents among the recipients
    const along = el("ul", { class: "a2a-along", "aria-live": "polite" });
    let peers: Peer[] = [];
    let copies: string[] = [];
    let open = asked;
    let known = false;
    const showAlong = () => {
      // half of it would name too few
      if (!known) return;
      let names = this.names(to.value);
      if (answer && asked) {
        const unnamed = query.checked ? [answer.sender_name] : [answer.sender_name, ...copies];
        // an answer reaches those it is meant for in any case, whoever else is named
        const always = open && !query.checked;
        toLabel.textContent = always
          ? this.t("a2a-ui-recipients-always", { names: unnamed.join(", ") })
          : this.t(query.checked ? "a2a-ui-recipients-query" : "a2a-ui-recipients-answer");
        to.placeholder = always ? "" : unnamed.join(", ");
        if (always) names = [...unnamed, ...names];
        else if (names.length === 0) names = unnamed;
      }
      names = names.map((n) => n.toLowerCase());
      const agents = peers.filter((p) => p.agent && p.state === "active" && (names.length === 0 || names.includes(p.name.toLowerCase())));
      along.replaceChildren(...agents.map((p) => el("li", {}, `${p.name}: ${this.readsAlong(p)}`)));
    };
    to.addEventListener("input", showAlong);
    query.addEventListener("change", showAlong);
    const choice = asked ? el("div", {}, el("label", {}, query, " ", this.t("a2a-ui-query")), el("p", {}, this.t("a2a-ui-query-hint"))) : null;
    const card = answer && asked
      ? this.op<{ state: string; copy_to: string[] }>("card", { id: answer.message_id }).then((c) => {
        copies = c.copy_to;
        // nothing waits for an answer any more: an ordinary message
        if (c.state !== "open") {
          open = query.checked = false;
          choice?.remove();
        }
      })
      : null;
    const others = this.op<{ entries: Peer[] }>("peers", { member: m.member }).then((r) => { peers = r.entries; });
    Promise.all([card, others]).then(() => { known = true; showAlong(); }, (e) => this.fail(e));
    const form = el("form", { class: "a2a-form" },
      choice,
      el("label", {}, toLabel, to), along,
      el("label", {}, this.t("a2a-ui-subject"), subject),
      el("label", {}, this.t("a2a-ui-body"), text),
      el("button", { type: "submit" }, this.t("a2a-ui-send")));
    form.addEventListener("submit", async (ev: Event) => {
      ev.preventDefault();
      this.note.replaceChildren();
      const params: Record<string, unknown> = { member: m.member, to: this.names(to.value), subject: subject.value, body: text.value };
      if (answer) params.inReplyTo = answer.message_id;
      if (asked && query.checked) params.query = true;
      const answers = open && !query.checked;
      const changed = (e: unknown) => e instanceof ApiError && e.error_id === "a2a.changed";
      const send = () => this.op<{ answered?: string[] }>("send", params);
      try {
        let sent;
        try {
          sent = await send();
        } catch (e) {
          // nothing was written: once more
          if (!changed(e)) throw e;
          sent = await send();
        }
        this.changed();
        this.view = "sent";
        await this.render();
        // answered or replaced meanwhile: the message went out, but as an ordinary one
        if (answers && !sent.answered) this.note.textContent = this.t("a2a-ui-not-answered");
      } catch (e) {
        if (changed(e)) this.note.textContent = this.t("a2a-ui-again");
        else this.fail(e);
      }
    });
    body.replaceChildren(form);
  }

  // ------------------------------------------------------------------------------------------
  // Teams

  private async teams(body: HTMLElement): Promise<void> {
    if (this.members.length === 0) body.append(el("p", {}, this.t("a2a-ui-no-teams")));
    for (const m of this.members) {
      const box = el("section", { class: "a2a-team" },
        el("h3", {}, m.team ? el("a", { href: objectHref(m.team) }, m.team_name) : m.team_name),
        el("div", {}, `${m.name} · ${this.memberState(m.state)}`));
      const tools = el("div", { class: "a2a-tools" });
      const act = (key: string, op: string, confirmKey?: string) =>
        el("button", {
          type: "button",
          onclick: async () => {
            if (confirmKey && !confirm(this.t(confirmKey))) return;
            try {
              await this.op(op, { member: m.member });
              this.changed();
              await this.reload();
            } catch (e) {
              this.fail(e);
              if (e instanceof ApiError && e.error_id === "a2a.sponsor_has_agents") this.showAgents(e);
            }
          },
        }, this.t(key));
      if (m.state === "invited") tools.append(act("a2a-ui-join", "join"), act("a2a-ui-leave", "leave", "a2a-ui-leave-confirm"));
      if (m.state === "active") {
        tools.append(act("a2a-ui-leave", "leave", "a2a-ui-leave-confirm"));
        try {
          const peers = await this.op<{ entries: Peer[] }>("peers", { member: m.member });
          const ul = el("ul", {});
          for (const p of peers.entries) {
            const along = this.readsAlong(p);
            ul.append(el("li", {}, `${p.name} (${this.memberState(p.state)})`, along ? ` · ${along}` : "", p.mission ? ` — ${p.mission}` : ""));
          }
          box.append(el("h4", {}, this.t("a2a-ui-members")), ul);
        } catch (e) {
          this.fail(e);
        }
        box.append(this.inviteForm(m));
      }
      box.append(tools);
      body.append(box);
    }
    if (this.mayFound) body.append(this.foundForm());
  }

  /** The agents that keep a sponsor in the team, with the page that removes them. */
  private showAgents(e: ApiError): void {
    const agents = (e.params.agents ?? []) as { id: string; name?: string }[];
    this.note.append(
      el("ul", {}, ...agents.map((a) => el("li", {}, a.name ?? a.id))),
      el("a", { href: pageHref("a2a", "agents") }, this.t("a2a-page-agents")));
  }

  private inviteForm(m: Member): HTMLElement {
    const account = el("input", { type: "text" }) as HTMLInputElement;
    const name = el("input", { type: "text" }) as HTMLInputElement;
    const mission = el("textarea", { rows: 3 }) as HTMLTextAreaElement;
    const form = el("form", { class: "a2a-form" },
      el("h4", {}, this.t("a2a-ui-invite")),
      el("label", {}, this.t("a2a-ui-invite-account"), account),
      el("label", {}, this.t("a2a-ui-invite-name"), name),
      el("label", {}, this.t("a2a-ui-mission"), mission),
      el("button", { type: "submit" }, this.t("a2a-ui-invite")));
    form.addEventListener("submit", async (ev: Event) => {
      ev.preventDefault();
      try {
        await this.op("invite", { member: m.member, account: account.value.trim(), name: name.value.trim(), mission: mission.value });
        this.changed();
        await this.render();
      } catch (e) {
        this.fail(e);
      }
    });
    return form;
  }

  private foundForm(): HTMLElement {
    const team = el("input", { type: "text" }) as HTMLInputElement;
    const name = el("input", { type: "text" }) as HTMLInputElement;
    const form = el("form", { class: "a2a-form" },
      el("h3", {}, this.t("a2a-ui-create-team")),
      el("label", {}, this.t("a2a-ui-team-name"), team),
      el("label", {}, this.t("a2a-ui-your-name"), name),
      el("button", { type: "submit" }, this.t("a2a-ui-create-team")));
    form.addEventListener("submit", async (ev: Event) => {
      ev.preventDefault();
      try {
        await this.op("createTeam", { name: team.value.trim(), memberName: name.value.trim() });
        this.changed();
        await this.reload();
      } catch (e) {
        this.fail(e);
      }
    });
    return form;
  }
}

customElements.define("a2a-mailbox", Mailbox);
