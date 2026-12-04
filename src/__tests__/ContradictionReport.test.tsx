import { fireEvent, screen, waitFor } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { ContradictionReport } from "../components/timeline/ContradictionReport";
import { TimelineMode } from "../components/modes/TimelineMode";
import { renderWithTheme } from "./test-utils";

const base = {
  created_at: Date.now(),
  reason: "newer_replaces_older",
  remainders: null,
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

test("the report is a tab of the timeline area", async () => {
  renderWithTheme(<TimelineMode onNavigate={() => {}} />);
  fireEvent.click(screen.getByRole("tab", { name: "Contradictions" }));
  expect(await screen.findByText("Replaced")).toBeInTheDocument();
});
