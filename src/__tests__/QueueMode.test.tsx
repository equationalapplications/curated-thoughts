import { fireEvent, screen, waitFor } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { QueueMode } from "../components/modes/QueueMode";
import { renderWithTheme } from "./test-utils";

const ROWS = [
  {
    fact_id: "fact_old",
    title: "Old fact",
    body: "The oldest fact body.",
    provenance: "librarian_inferred",
    entity_id: "ent_1",
    evidence_quote: "…the oldest fact body…",
    source_document: "stated/kurt/2026/note.md",
    attributed_speaker: null,
    instruction_source: null,
    age_days: 12,
  },
  {
    fact_id: "fact_new",
    title: "New fact",
    body: "A newer fact body.",
    provenance: null,
    entity_id: "ent_1",
    evidence_quote: null,
    source_document: null,
    attributed_speaker: "kurt",
    instruction_source: null,
    age_days: 0,
  },
];

const DENIED = [
  {
    document_path: "documents/old.md",
    chunk_hash: "abc",
    fact_text_hash: "def",
    denied_by: "human:kurt",
    denied_at: "2026-10-01T00:00:00+00:00",
  },
];

function defaultInvoke(cmd: string, args?: Record<string, unknown>) {
  if (cmd === "queue_list_cmd") return Promise.resolve(ROWS);
  if (cmd === "queue_denied_cmd") return Promise.resolve(DENIED);
  if (cmd === "queue_confirm_cmd") return Promise.resolve();
  if (cmd === "queue_deny_cmd") return Promise.resolve();
  if (cmd === "queue_undeny_cmd") return Promise.resolve();
  if (cmd === "queue_capture_cmd")
    return Promise.resolve("stated/kurt/2026/x.md");
  void args;
  return Promise.resolve(null);
}

beforeEach(() => {
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation(defaultInvoke);
});

test("renders rows with evidence quote, aging, and unconfirmed wording", async () => {
  renderWithTheme(<QueueMode />);
  expect(
    await screen.findByRole("heading", { name: /confirmation queue \(2\)/i }),
  ).toBeInTheDocument();
  expect(await screen.findByText("The oldest fact body.")).toBeInTheDocument();
  expect(screen.getByText(/12 days old/i)).toBeInTheDocument();
  expect(screen.getByText(/today/i)).toBeInTheDocument();
  // The queue word is "unconfirmed" — never "pending" (Rule 3).
  expect(screen.getAllByText(/librarian inferred/i).length).toBeGreaterThan(0);
  expect(screen.getByText("unclassified")).toBeInTheDocument();
  expect(screen.getByText(/…the oldest fact body…/)).toBeInTheDocument();
  expect(screen.getByText(/stated\/kurt\/2026\/note\.md/)).toBeInTheDocument();
  // queue word guard: the word "pending" must not label queue state.
  expect(screen.queryByText(/pending/i)).not.toBeInTheDocument();
});

test("bulk select + confirm selected confirms each checked fact", async () => {
  renderWithTheme(<QueueMode />);
  await screen.findByText("The oldest fact body.");
  fireEvent.click(screen.getByLabelText("Select Old fact"));
  fireEvent.click(screen.getByLabelText("Select New fact"));
  fireEvent.click(screen.getByRole("button", { name: /confirm selected/i }));
  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith("queue_confirm_cmd", {
      factId: "fact_old",
    });
    expect(invoke).toHaveBeenCalledWith("queue_confirm_cmd", {
      factId: "fact_new",
    });
  });
});

test("capture box routes a fresh statement through queue_capture_cmd", async () => {
  renderWithTheme(<QueueMode />);
  await screen.findByText("The oldest fact body.");
  fireEvent.change(screen.getByLabelText(/state something new/i), {
    target: { value: "Alpha ships on Fridays." },
  });
  fireEvent.click(
    screen.getByRole("button", { name: /capture statement/i }),
  );
  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith("queue_capture_cmd", {
      text: "Alpha ships on Fridays.",
    });
  });
  await screen.findByRole("status");
  expect(screen.getByRole("status").textContent).toMatch(/captured to/i);
});

test("denied section lists denials and undeny invokes the command", async () => {
  renderWithTheme(<QueueMode />);
  expect(await screen.findByText(/documents\/old\.md/)).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: /undeny/i }));
  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith("queue_undeny_cmd", {
      key: {
        document_path: "documents/old.md",
        chunk_hash: "abc",
        fact_text_hash: "def",
      },
    });
  });
});

const SIGNATURES = [
  {
    fact_id: "fact_sig",
    proposal_id: null,
    item_ids: [],
    title: "Deploy port",
    body: "The deploy port is 9090.",
    attributed_speaker: "kurt",
    source_document: "agents/supersessions/a.md",
  },
  {
    fact_id: null,
    proposal_id: "prop_1",
    item_ids: ["item_1"],
    title: "Build host",
    body: "The build host is atlas.",
    attributed_speaker: "kurt",
    source_document: "agents/supersessions/b.md",
  },
];

function withSignatures(cmd: string, args?: unknown) {
  if (cmd === "signature_list_cmd") return Promise.resolve(SIGNATURES);
  if (cmd === "resolve_proposal_cmd") return Promise.resolve({});
  return defaultInvoke(cmd, args as Record<string, unknown>);
}

test("shows the Your corrections section only when something waits", async () => {
  renderWithTheme(<QueueMode />);
  await screen.findByText("The oldest fact body.");
  expect(screen.queryByText(/your corrections/i)).not.toBeInTheDocument();
});

test("signing a fact correction confirms the fact", async () => {
  vi.mocked(invoke).mockImplementation(withSignatures);
  renderWithTheme(<QueueMode />);
  expect(
    await screen.findByRole("heading", { name: /your corrections \(2\)/i }),
  ).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Sign Deploy port" }));
  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith("queue_confirm_cmd", {
      factId: "fact_sig",
    });
  });
});

test("signing a routed correction approves its proposal as the person", async () => {
  vi.mocked(invoke).mockImplementation(withSignatures);
  renderWithTheme(<QueueMode />);
  fireEvent.click(
    await screen.findByRole("button", { name: "Sign Build host" }),
  );
  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith("resolve_proposal_cmd", {
      proposalId: "prop_1",
      decisions: [{ item_id: "item_1", decision: "accept" }],
      rejectReason: null,
      autoApprove: false,
    });
  });
});

test("a failed signature request keeps the confirmation queue", async () => {
  vi.mocked(invoke).mockImplementation((cmd: string) => {
    if (cmd === "signature_list_cmd") return Promise.reject("signatures down");
    return defaultInvoke(cmd);
  });
  renderWithTheme(<QueueMode />);
  expect(await screen.findByText("The oldest fact body.")).toBeInTheDocument();
  expect(screen.getByRole("alert")).toHaveTextContent("signatures down");
  expect(screen.getByText(/documents\/old\.md/)).toBeInTheDocument();
});

test("an emptied signature list applies even when the denied list fails", async () => {
  let refreshed = false;
  vi.mocked(invoke).mockImplementation((cmd: string, args?: unknown) => {
    if (cmd === "signature_list_cmd")
      return Promise.resolve(refreshed ? [] : SIGNATURES);
    if (cmd === "queue_denied_cmd" && refreshed)
      return Promise.reject("denied down");
    if (cmd === "queue_confirm_cmd") refreshed = true;
    return withSignatures(cmd, args);
  });
  renderWithTheme(<QueueMode />);
  fireEvent.click(
    await screen.findByRole("button", { name: "Sign Deploy port" }),
  );
  expect(await screen.findByRole("alert")).toHaveTextContent("denied down");
  await waitFor(() =>
    expect(screen.queryByText(/your corrections/i)).not.toBeInTheDocument(),
  );
});

test("Sign stays disabled until the list has refreshed", async () => {
  let lists = 0;
  let release: (rows: unknown) => void = () => {};
  vi.mocked(invoke).mockImplementation((cmd: string) => {
    if (cmd === "signature_list_cmd") {
      lists += 1;
      return lists === 1
        ? Promise.resolve(SIGNATURES)
        : new Promise((resolve) => (release = resolve));
    }
    return withSignatures(cmd);
  });
  renderWithTheme(<QueueMode />);
  const button = await screen.findByRole("button", {
    name: "Sign Deploy port",
  });
  fireEvent.click(button);
  await waitFor(() => expect(lists).toBe(2));
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(button).toBeDisabled();
  release([]);
  await waitFor(() =>
    expect(screen.queryByText(/your corrections/i)).not.toBeInTheDocument(),
  );
});

test("a slow first load cannot clear what a signing refresh published", async () => {
  let lists = 0;
  let failFirst: (reason: unknown) => void = () => {};
  vi.mocked(invoke).mockImplementation((cmd: string) => {
    if (cmd === "queue_list_cmd" && ++lists === 1)
      return new Promise((_, reject) => (failFirst = reject));
    return withSignatures(cmd);
  });
  renderWithTheme(<QueueMode />);
  fireEvent.click(
    await screen.findByRole("button", { name: "Sign Deploy port" }),
  );
  expect(await screen.findByText("The oldest fact body.")).toBeInTheDocument();
  failFirst("stale load");
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(screen.getByText("The oldest fact body.")).toBeInTheDocument();
  expect(screen.queryByText("stale load")).not.toBeInTheDocument();
});

test("the corrections section does not attribute every row to the person", async () => {
  vi.mocked(invoke).mockImplementation(withSignatures);
  renderWithTheme(<QueueMode />);
  expect(
    await screen.findByText(/others were applied automatically/i),
  ).toBeInTheDocument();
});

test("empty queue shows the queue-clear empty state", async () => {
  vi.mocked(invoke).mockImplementation((cmd: string) => {
    if (cmd === "queue_list_cmd") return Promise.resolve([]);
    if (cmd === "queue_denied_cmd") return Promise.resolve([]);
    return Promise.resolve(null);
  });
  renderWithTheme(<QueueMode />);
  expect(await screen.findByText(/queue clear/i)).toBeInTheDocument();
});
