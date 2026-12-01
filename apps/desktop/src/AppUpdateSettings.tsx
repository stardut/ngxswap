import { invoke } from '@tauri-apps/api/core';
import { getVersion } from '@tauri-apps/api/app';
import { useEffect, useState } from 'react';

type UpdateAction = 'check' | 'install';

export function AppUpdateSettings({ busy }: { busy: boolean }) {
  const [currentVersion, setCurrentVersion] = useState('');
  const [available, setAvailable] = useState<string | null>();
  const [action, setAction] = useState<UpdateAction>();
  const [error, setError] = useState('');

  useEffect(() => {
    void getVersion().then(setCurrentVersion).catch((cause: unknown) => setError(String(cause)));
  }, []);

  async function check() {
    setAction('check');
    setAvailable(undefined);
    setError('');
    try {
      setAvailable(await invoke<string | null>('check_app_update'));
    } catch (cause) {
      setError(String(cause));
    } finally {
      setAction(undefined);
    }
  }

  async function install(version: string) {
    setAction('install');
    setError('');
    try {
      await invoke('install_app_update', { version });
    } catch (cause) {
      setError(String(cause));
      setAvailable(undefined);
      setAction(undefined);
    }
  }

  return (
    <section className="settings-group">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h2>应用更新</h2>
          {currentVersion && <p className="text-sm text-muted">当前版本 {currentVersion}</p>}
        </div>
        <div className="flex flex-wrap gap-2">
          <button type="button" className="control" disabled={busy || Boolean(action)} onClick={() => void check()}>
            {action === 'check' ? '正在检查…' : '检查更新'}
          </button>
          {available && (
            <button type="button" className="control primary" disabled={busy || Boolean(action)} onClick={() => void install(available)}>
              {action === 'install' ? '正在安装…' : `安装 ${available} 并重启`}
            </button>
          )}
        </div>
      </div>
      {available === null && <p role="status" className="settings-feedback">当前已是最新版本。</p>}
      {error && <pre role="alert" className="form-error settings-feedback">{error}</pre>}
    </section>
  );
}
