import { useEffect } from 'react';
import type { Toast } from '../types';
import { AlertIcon, CheckIcon, InfoIcon, XIcon } from './icons';

interface ToastsProps {
  toasts: Toast[];
  onDismiss: (id: number) => void;
}

function ToastCard({ toast, onDismiss }: { toast: Toast; onDismiss: (id: number) => void }) {
  useEffect(() => {
    const timer = window.setTimeout(() => onDismiss(toast.id), toast.tone === 'error' ? 9000 : 5000);
    return () => window.clearTimeout(timer);
  }, [toast.id, toast.tone, onDismiss]);

  const Icon = toast.tone === 'ok' ? CheckIcon : toast.tone === 'error' ? AlertIcon : InfoIcon;

  return (
    <div className={`toast toast--${toast.tone}`} role={toast.tone === 'error' ? 'alert' : 'status'}>
      <Icon size={18} className="toast__icon" />
      <div className="toast__body">
        <p className="toast__message">{toast.message}</p>
        {toast.detail && <p className="toast__detail">{toast.detail}</p>}
      </div>
      <button
        type="button"
        className="icon-btn icon-btn--small toast__close"
        onClick={() => onDismiss(toast.id)}
        aria-label="Dismiss notification"
      >
        <XIcon size={14} />
      </button>
    </div>
  );
}

export function Toasts({ toasts, onDismiss }: ToastsProps) {
  return (
    <div className="toasts">
      {toasts.map((toast) => (
        <ToastCard key={toast.id} toast={toast} onDismiss={onDismiss} />
      ))}
    </div>
  );
}
