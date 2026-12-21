/**
 * The native shell's structured failure for the ruling commands (#320). Mirrors
 * `src-tauri/src/command_error.rs`: the GUI branches on `code` and `unconfirmed`, never on the
 * wording of `message`, so either side can reword a message without breaking the branch.
 */

import { invoke } from "@tauri-apps/api/core";

/** The service's machine-readable failure reasons (`reviewer_domain::ApiErrorCode`); `recorded_not_reloaded` means it DID commit. */
export type ApiErrorCode = "stale_form" | "no_effect_changed" | "recorded_not_reloaded";

/** A failed ruling command, as the forms receive it. */
export class CommandError extends Error {
  /** The service's failure reason, when it gave one. */
  readonly code: ApiErrorCode | null;
  /** True when the write may already have committed (request or reply lost, unreadable, or a proxy 5xx). */
  readonly unconfirmed: boolean;

  constructor(message: string, options: { code?: ApiErrorCode | null; unconfirmed?: boolean } = {}) {
    super(message);
    this.name = "CommandError";
    this.code = options.code ?? null;
    this.unconfirmed = options.unconfirmed ?? false;
  }
}

/** Wrap whatever `invoke` rejected with: the `{ message, code, unconfirmed }` object, or text. */
function toCommandError(raw: unknown): CommandError {
  if (raw instanceof CommandError) return raw;
  if (typeof raw === "object" && raw !== null && typeof (raw as { message?: unknown }).message === "string") {
    // The native shell already dropped any code it does not know, so `code` is a known one or null.
    const shape = raw as { message: string; code?: ApiErrorCode | null; unconfirmed?: boolean };
    return new CommandError(shape.message, { code: shape.code, unconfirmed: shape.unconfirmed });
  }
  return new CommandError(String(raw));
}

/** Call a native command whose rejection is a `CommandError`, and rethrow it as one. */
export async function invokeChecked<T>(command: string, args: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (raw) {
    throw toCommandError(raw);
  }
}

/** The form was loaded against a record that changed meanwhile: reload, then decide again. */
export function isStaleForm(error: unknown): boolean {
  return error instanceof CommandError && error.code === "stale_form";
}

/** The "no effect" preview the reviewer saw no longer matches what the write would do (#321): preview again. */
export function isNoEffectChanged(error: unknown): boolean {
  return error instanceof CommandError && error.code === "no_effect_changed";
}

/** The ruling WAS recorded, but the service could not read the record back (#397): reload, never say "refused". */
export function isRecordedNotReloaded(error: unknown): boolean {
  return error instanceof CommandError && error.code === "recorded_not_reloaded";
}

/** The outcome is unknown: the ruling may already be live, so do not say "refused". */
export function isUnconfirmed(error: unknown): boolean {
  return error instanceof CommandError && error.unconfirmed;
}

/** The text to show for any thrown value (`String(error)` would prefix an Error's name). */
export function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}
