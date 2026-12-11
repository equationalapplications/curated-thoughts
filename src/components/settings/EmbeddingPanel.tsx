import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { guardListen, safeUnlisten } from "../../lib/events";
import {
  EmbeddingPrivacyStatus,
  getEmbeddingPrivacyStatus,
} from "../../lib/tauri";

export function EmbeddingPanel() {
  const [status, setStatus] = useState<EmbeddingPrivacyStatus | null>(null);

  useEffect(() => {
    let active = true;
    let latest = 0;
    const read = async () => {
      const request = ++latest;
      let next: EmbeddingPrivacyStatus | null = null;
      try {
        next = await getEmbeddingPrivacyStatus();
      } catch (err) {
        console.warn("[embedding] privacy status read failed", err);
      }
      if (active && request === latest) {
        setStatus(next);
      }
    };

    void read();
    const unlisten = guardListen(
      listen("privacy-mode-changed", () => void read()),
      "privacy-mode-changed",
    );

    return () => {
      active = false;
      void safeUnlisten(unlisten);
    };
  }, []);

  return (
    <div className="model-panel">
      <h3>Embeddings</h3>
      <p className="settings-hint">
        Local vector engine: <strong>MiniLM-L6-V2 (fastembed)</strong>
      </p>
      {status?.fastembed_gated && (
        <p className="settings-hint" role="alert">
          {`Search is running degraded. Strict privacy mode blocks the local vector model download, and the model is not in the local cache. ${status.unembedded_entries} facts have no embedding; new facts are still saved. To restore it, change the privacy mode and restart the app so the model can download.`}
        </p>
      )}
      {(!status || status.profile_kind === "local") && (
        <p className="settings-hint">
          Runs entirely in-process. No external service is required.
        </p>
      )}
      {status?.gated && (
        <p className="settings-hint" role="alert">
          {status.profile_kind === "local"
            ? `Your embed profile points at an Ollama endpoint that is not loopback (required while Strict is on). Strict privacy mode blocks it, so semantic search is degraded: ${status.unembedded_chunks} document chunks and ${status.unembedded_entries} facts have no embedding. Point OLLAMA_HOST at a loopback address (127.0.0.1 or localhost) or change the privacy mode in Settings.`
            : `Search is running degraded. Strict privacy mode blocks the external embedding service in your configuration. ${status.unembedded_chunks} document chunks and ${status.unembedded_entries} facts have no embedding. To restore semantic search, choose a local embedding model or change the privacy mode. Then run Maintenance → Re-embed — or simply keep using the app: once the block is removed, the reconcile ticks re-queue the affected documents in bounded batches and the sweeps backfill every fact automatically.`}
        </p>
      )}
    </div>
  );
}
