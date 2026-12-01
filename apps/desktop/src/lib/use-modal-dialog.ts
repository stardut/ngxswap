import { useEffect, useRef } from 'react';

export function useModalDialog(onClose: () => void) {
  const dialog = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    dialog.current?.showModal();
  }, []);

  async function close() {
    const element = dialog.current;
    if (!element?.open || element.inert) return;

    element.inert = true;
    element.setAttribute('data-closing', '');
    await Promise.allSettled(element.getAnimations().map((animation) => animation.finished));
    if (!element.isConnected) return;

    element.close();
    onClose();
  }

  return { dialog, close };
}
