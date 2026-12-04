/* tslint:disable */
/* eslint-disable */

export function decrypt_dm_envelope(envelope_json: string, my_seed_b64: string, is_mine: boolean): string;

export function decrypt_project_dm_envelope(ciphertext_b64: string, nonce_b64: string, kem_ct_b64: string, wrapped_cek_b64: string, recipient_uid: number, key_id: number, my_seed_b64: string): string;

export function encrypt_dm_envelope(plaintext: string, recipient_key_id: number, recipient_pub_b64: string, sender_key_id: number, sender_pub_b64: string): string;

export function encrypt_project_dm_envelope(plaintext: string, recipients_json: string): string;

export function generate_keypair_with_backup(passphrase: string): string;

export function unwrap_private_key_backup(passphrase: string, encrypted_private_key_b64: string, kdf_salt_b64: string, kdf_params: string, nonce_b64: string, expected_public_key_b64: string): string;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly decrypt_dm_envelope: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly decrypt_project_dm_envelope: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number, l: number) => [number, number, number, number];
    readonly encrypt_dm_envelope: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number) => [number, number, number, number];
    readonly encrypt_project_dm_envelope: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly generate_keypair_with_backup: (a: number, b: number) => [number, number, number, number];
    readonly unwrap_private_key_backup: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number, l: number) => [number, number, number, number];
    readonly __wbindgen_exn_store: (a: number) => void;
    readonly __externref_table_alloc: () => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
