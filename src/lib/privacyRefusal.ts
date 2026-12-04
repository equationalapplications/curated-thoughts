/** Mirrors `embedder::DOWNLOAD_PRIVACY_REFUSAL_MSG` (#393 W8.5). */
export const DOWNLOAD_PRIVACY_REFUSAL_MSG =
  "privacy-mode-strict: downloads are disabled";

export const DOWNLOAD_REFUSAL_INSTRUCTION =
  "Switch out of Strict to download local runtime/model artifacts.";

/** Prefix match, like the Rust predicate: appended hints keep matching. */
export const isDownloadPrivacyRefusal = (message: string): boolean =>
  message.startsWith(DOWNLOAD_PRIVACY_REFUSAL_MSG);
