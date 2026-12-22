import { useEffect, useRef, useState, type FormEvent } from 'react';
import { errorMessage } from '../lib/api';
import { buildCustomServer, formatAddress, type CustomServerDraft } from '../lib/custom';
import type { CustomServer } from '../types';
import { XIcon } from './icons';

interface AddServerDialogProps {
  /** When set, the dialog edits this server instead of adding a new one. */
  editing: CustomServer | null;
  onClose: () => void;
  onSave: (server: CustomServer, original: CustomServer | null) => Promise<void>;
}

type Field = 'address' | 'name' | 'queryPort' | 'mods';

function initialDraft(editing: CustomServer | null): CustomServerDraft {
  if (!editing) return { address: '', name: '', queryPort: '', mods: '' };
  return {
    address: formatAddress(editing.ip, editing.gamePort),
    name: editing.name,
    queryPort: editing.queryPort === null ? '' : String(editing.queryPort),
    mods: editing.mods.map((mod) => mod.steamWorkshopId).join(', '),
  };
}

/**
 * Native modal `<dialog>` for adding or editing a private server. Render it with
 * a `key` that changes per server so the draft resets; unmounting closes it.
 */
export function AddServerDialog({ editing, onClose, onSave }: AddServerDialogProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const addressRef = useRef<HTMLInputElement>(null);
  const nameRef = useRef<HTMLInputElement>(null);
  const queryRef = useRef<HTMLInputElement>(null);
  const modsRef = useRef<HTMLTextAreaElement>(null);

  const [draft, setDraft] = useState<CustomServerDraft>(() => initialDraft(editing));
  const [error, setError] = useState<{ field: Field | null; message: string } | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (dialog && !dialog.open) dialog.showModal();
    addressRef.current?.focus();
  }, []);

  function update(patch: Partial<CustomServerDraft>) {
    setDraft((prev) => ({ ...prev, ...patch }));
    if (error?.field && error.field in patch) setError(null);
  }

  function close() {
    dialogRef.current?.close();
  }

  function focusField(field: Field | null) {
    if (field === 'address') addressRef.current?.focus();
    else if (field === 'name') nameRef.current?.focus();
    else if (field === 'queryPort') queryRef.current?.focus();
    else if (field === 'mods') modsRef.current?.focus();
  }

  async function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (saving) return;
    const result = buildCustomServer(draft);
    if (!result.ok) {
      setError({ field: result.field, message: result.error });
      focusField(result.field);
      return;
    }
    setSaving(true);
    setError(null);
    try {
      await onSave(result.value, editing);
      close();
    } catch (err) {
      setError({ field: null, message: errorMessage(err) });
    } finally {
      setSaving(false);
    }
  }

  const invalid = (field: Field) => (error?.field === field ? true : undefined);
  const describedBy = (field: Field, hintId: string) =>
    error?.field === field ? `${hintId} server-form-error` : hintId;

  return (
    <dialog
      ref={dialogRef}
      className="dialog"
      aria-labelledby="server-dialog-title"
      aria-describedby="server-dialog-desc"
      onClose={onClose}
      onCancel={(event) => {
        if (saving) event.preventDefault();
      }}
    >
      <form className="dialog__form" onSubmit={handleSubmit} noValidate>
        <div className="dialog__head">
          <h1 id="server-dialog-title" className="dialog__title">
            {editing ? 'Edit private server' : 'Add private server'}
          </h1>
          <button type="button" className="icon-btn" onClick={close} aria-label="Close dialog">
            <XIcon size={18} />
          </button>
        </div>
        <p id="server-dialog-desc" className="dialog__desc">
          For servers that are not listed on DayZSA Launcher. Zeleno saves the address on this
          computer and connects with <code>-connect</code>.
        </p>

        <div className="dialog__fields">
          <div className="field field--wide">
            <label htmlFor="server-address">Server address</label>
            <input
              ref={addressRef}
              id="server-address"
              type="text"
              className="input input--mono"
              value={draft.address}
              onChange={(event) => update({ address: event.target.value })}
              placeholder="203.0.113.10:2302"
              autoComplete="off"
              spellCheck={false}
              required
              aria-invalid={invalid('address')}
              aria-describedby={describedBy('address', 'server-address-hint')}
            />
            <p id="server-address-hint" className="field__hint">
              IP address or hostname and the game port. IPv6 goes in brackets, like{' '}
              <code>[2001:db8::1]:2302</code>.
            </p>
          </div>

          <div className="field">
            <label htmlFor="server-name">Name</label>
            <input
              ref={nameRef}
              id="server-name"
              type="text"
              value={draft.name}
              onChange={(event) => update({ name: event.target.value })}
              placeholder="Private server"
              maxLength={80}
              autoComplete="off"
              spellCheck={false}
              aria-invalid={invalid('name')}
              aria-describedby={describedBy('name', 'server-name-hint')}
            />
            <p id="server-name-hint" className="field__hint">
              Optional. Shown in your list.
            </p>
          </div>

          <div className="field">
            <label htmlFor="server-query-port">Query port</label>
            <input
              ref={queryRef}
              id="server-query-port"
              type="text"
              inputMode="numeric"
              className="input--mono"
              value={draft.queryPort}
              onChange={(event) => update({ queryPort: event.target.value })}
              placeholder="Game port + 1"
              autoComplete="off"
              aria-invalid={invalid('queryPort')}
              aria-describedby={describedBy('queryPort', 'server-query-port-hint')}
            />
            <p id="server-query-port-hint" className="field__hint">
              For live players and ping. Leave empty to try game port + 1.
            </p>
          </div>

          <div className="field field--wide">
            <label htmlFor="server-mods">Mods</label>
            <textarea
              ref={modsRef}
              id="server-mods"
              rows={2}
              className="input--mono"
              value={draft.mods}
              onChange={(event) => update({ mods: event.target.value })}
              placeholder="1559212036, 1564026768"
              autoComplete="off"
              spellCheck={false}
              aria-invalid={invalid('mods')}
              aria-describedby={describedBy('mods', 'server-mods-hint')}
            />
            <p id="server-mods-hint" className="field__hint">
              Workshop IDs or Steam Workshop links, separated by commas. Subscribe to each mod in
              Steam first; Zeleno does not download mods.
            </p>
          </div>
        </div>

        {error && (
          <p id="server-form-error" className="form-error" role="alert">
            {error.message}
          </p>
        )}

        <div className="dialog__actions">
          <button type="button" className="btn btn--ghost" onClick={close} disabled={saving}>
            Cancel
          </button>
          <button type="submit" className="btn btn--primary" disabled={saving}>
            {saving ? 'Saving…' : editing ? 'Save changes' : 'Add server'}
          </button>
        </div>
      </form>
    </dialog>
  );
}
