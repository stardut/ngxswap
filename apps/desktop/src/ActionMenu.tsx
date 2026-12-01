import { useLayoutEffect, useRef, type ReactNode } from 'react';
import { createPortal } from 'react-dom';

export function ActionMenuPanel({ label, anchor, point, onClose, children }: {
  label: string;
  anchor: HTMLElement;
  point: { x: number; y: number };
  onClose: () => void;
  children: ReactNode;
}) {
  const popup = useRef<HTMLDivElement>(null);

  function close() {
    anchor.focus({ preventScroll: true });
    onClose();
  }

  useLayoutEffect(() => {
    const panel = popup.current;
    if (!panel) return;
    const { offsetWidth: width, offsetHeight: height } = panel;
    const { x, y } = point;
    panel.style.left = Math.max(8, Math.min(x, window.innerWidth - width - 8)) + 'px';
    panel.style.top = (y + height + 8 <= window.innerHeight ? y : Math.max(8, y - height)) + 'px';
    panel.querySelector<HTMLButtonElement>('button:not(:disabled)')?.focus();
    function dismiss(event: Event) {
      if (event.target instanceof Node && !panel?.contains(event.target)) onClose();
    }
    window.addEventListener('pointerdown', dismiss);
    window.addEventListener('focusin', dismiss);
    window.addEventListener('resize', close);
    window.addEventListener('scroll', close, true);
    return () => {
      window.removeEventListener('pointerdown', dismiss);
      window.removeEventListener('focusin', dismiss);
      window.removeEventListener('resize', close);
      window.removeEventListener('scroll', close, true);
    };
  }, [anchor, point, onClose]);

  return createPortal(
    <div ref={popup} className="action-menu" role="group" aria-label={label} data-no-sort
      onKeyDown={(event) => {
        if (event.key === 'Escape') {
          event.stopPropagation();
          close();
        }
        if (event.key === 'Tab') close();
        if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
          event.preventDefault();
          const buttons = [...event.currentTarget.querySelectorAll<HTMLButtonElement>('button:not(:disabled)')];
          const index = buttons.indexOf(document.activeElement as HTMLButtonElement);
          const direction = event.key === 'ArrowDown' ? 1 : -1;
          buttons[(index + direction + buttons.length) % buttons.length]?.focus();
        }
      }}
      onClick={(event) => {
        if (event.target instanceof Element && event.target.closest('button')) close();
      }}
    >{children}</div>, document.body,
  );
}
