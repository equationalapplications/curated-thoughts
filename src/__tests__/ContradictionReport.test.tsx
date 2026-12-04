import { fireEvent, screen, waitFor } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { ContradictionReport } from "../components/timeline/ContradictionReport";
import { TimelineMode } from "../components/modes/TimelineMode";
import { renderWithTheme } from "./test-utils";

const base = {
  created_at: Date.now(),
  reason: "newer_replaces_older",
  detector: "supersession_deposit",
  target_id: "fact_t",
  target_title: "Old port",
  incoming_id: "fact_i",
  incoming_title: "New port",
  proposal_id: null,
  proposal_status: null,
  source_path: null,
  reverses_id: null,
  can_reverse: false,
  can_retire_older: false,
};

const ROWS = [
  { ...base, id: "clog_r", verdict: "retire", can_reverse: true },
  {
    ...base,
    id: "clog_k",
    verdict: "keep_both",
    reason: "partial_conflict",
    can_retire_older: true,
  },
  {
    ...base,
    id: "clog_p",
    verdict: "route",
    reason: "human_target",
    incoming_id: null,
    incoming_title: null,
    proposal_id: "prop_1",
    proposal_status: "pending",
  },
];

beforeEach(() => {
  vi.mocked(invoke).mockReset();
  vi.mocked(invoke).mockImplementation((cmd: string) => {
    if (cmd === "contradiction_report_cmd") return Promise.resolve(ROWS);
    if (cmd === "list_events_cmd") return Promise.resolve([]);
    return Promise.resolve(null);
  });
});

test("lists each verdict with titles and the live proposal state", async () => {
  renderWithTheme(<ContradictionReport />);
  expect(await screen.findByText("Replaced")).toBeInTheDocument();
  expect(screen.getByText("Open conflict")).toBeInTheDocument();
  expect(screen.getByText("Sent to you")).toBeInTheDocument();
  expect(screen.getAllByText("Old port")).toHaveLength(3);
  expect(screen.getByText(/proposal: pending/i)).toBeInTheDocument();
});

test("reverse and retire-older call their commands", async () => {
  renderWithTheme(<ContradictionReport />);
  fireEvent.click(await screen.findByRole("button", { name: "Reverse" }));
  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith("contradiction_reverse_cmd", {
      logId: "clog_r",
    });
  });
  const older = screen.getByRole("button", { name: "Retire the older fact" });
  await waitFor(() => expect(older).toBeEnabled());
  fireEvent.click(older);
  await waitFor(() => {
    expect(invoke).toHaveBeenCalledWith("contradiction_retire_older_cmd", {
      logId: "clog_k",
    });
  });
});

test("a refused reversal is shown to the person", async () => {
  vi.mocked(invoke).mockImplementation((cmd: string) => {
    if (cmd === "contradiction_report_cmd") return Promise.resolve(ROWS);
    return Promise.reject("the replacement is no longer live: fact_i");
  });
  renderWithTheme(<ContradictionReport />);
  fireEvent.click(await screen.findByRole("button", { name: "Reverse" }));
  expect(await screen.findByRole("alert")).toHaveTextContent(/no longer live/);
});

const chooseFilter = (value: string) =>
  fireEvent.change(screen.getByRole("combobox"), { target: { value } });

test("a late answer for an earlier filter is ignored", async () => {
  let release: (rows: unknown) => void = () => {};
  vi.mocked(invoke).mockImplementation((_cmd: string, args?: unknown) => {
    const { filter } = args as { filter: { since_ms?: number } };
    return filter.since_ms === undefined
      ? new Promise((resolve) => (release = resolve))
      : Promise.resolve([]);
  });
  renderWithTheme(<ContradictionReport />);
  chooseFilter("7");
  expect(
    await screen.findByText("No contradictions recorded."),
  ).toBeInTheDocument();
  release(ROWS);
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(screen.queryByText("Replaced")).not.toBeInTheDocument();
});

test("a successful read clears an earlier load error", async () => {
  vi.mocked(invoke).mockImplementationOnce(() => Promise.reject("db is busy"));
  renderWithTheme(<ContradictionReport />);
  expect(await screen.findByRole("alert")).toHaveTextContent("db is busy");
  chooseFilter("30");
  expect(await screen.findByText("Replaced")).toBeInTheDocument();
  expect(screen.queryByRole("alert")).not.toBeInTheDocument();
});

const fullPage = () =>
  Array.from({ length: 200 }, (_, i) => ({
    ...ROWS[0],
    id: `clog_${i}`,
    created_at: 1000 - i,
    can_reverse: false,
  }));

test("a failed older page keeps the rows already shown", async () => {
  const page = fullPage();
  vi.mocked(invoke).mockImplementation((_cmd: string, args?: unknown) => {
    const { filter } = args as { filter: { before_id?: string } };
    return filter.before_id
      ? Promise.reject("db is busy")
      : Promise.resolve(page);
  });
  renderWithTheme(<ContradictionReport />);
  fireEvent.click(await screen.findByRole("button", { name: "Load older" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("db is busy");
  expect(screen.getAllByText("Replaced")).toHaveLength(200);
  expect(
    screen.getByRole("button", { name: "Load older" }),
  ).toBeInTheDocument();
});

test("older rows are reachable past the first page", async () => {
  const page = fullPage();
  vi.mocked(invoke).mockImplementation((_cmd: string, args?: unknown) => {
    const { filter } = args as { filter: { before_id?: string } };
    return Promise.resolve(filter.before_id ? [ROWS[1]] : page);
  });
  renderWithTheme(<ContradictionReport />);
  fireEvent.click(await screen.findByRole("button", { name: "Load older" }));
  expect(await screen.findByText("Open conflict")).toBeInTheDocument();
  expect(invoke).toHaveBeenCalledWith("contradiction_report_cmd", {
    filter: { limit: 200, before_ms: 801, before_id: "clog_199" },
  });
  // The first page once, then only the older one.
  expect(invoke).toHaveBeenCalledTimes(2);
  expect(
    screen.queryByRole("button", { name: "Load older" }),
  ).not.toBeInTheDocument();
});

test("the report is a tab of the timeline area", async () => {
  renderWithTheme(<TimelineMode onNavigate={() => {}} />);
  fireEvent.click(screen.getByRole("tab", { name: "Contradictions" }));
  expect(await screen.findByText("Replaced")).toBeInTheDocument();
});
