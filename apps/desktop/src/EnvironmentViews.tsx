import { ChevronDown, X } from 'lucide-react';
import { useEffect, useId, useState, type FormEvent, type ReactNode } from 'react';
import { useModalDialog } from './lib/use-modal-dialog';
import { nginxLogs, type Installation, type LogLevel, type ToolAction } from './lib/nginx-api';

export function EnvironmentDialog({ title, wide, children, onClose }: {
  title: string;
  wide?: boolean;
  children: ReactNode;
  onClose: () => void;
}) {
  const { dialog, close } = useModalDialog(onClose);
  const titleId = useId();

  return <dialog ref={dialog} aria-labelledby={titleId}
    className={wide ? 'app-dialog compact-dialog environment-dialog log-dialog' : 'app-dialog compact-dialog environment-dialog'}
    onCancel={(event) => { event.preventDefault(); void close(); }}>
    <header className="dialog-heading">
      <h2 id={titleId}>{title}</h2>
      <button type="button" className="icon-button" title="关闭" aria-label="关闭" onClick={close}><X size={17} /></button>
    </header>
    <div className="environment-dialog-content">{children}</div>
  </dialog>;
}

export function LogsView() {
  const [lines, setLines] = useState(100);
  const [level, setLevel] = useState<LogLevel>('all');
  const [log, setLog] = useState<Awaited<ReturnType<typeof nginxLogs>>>();
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(true);
  const [refresh, setRefresh] = useState(0);

  useEffect(() => {
    let active = true;
    setBusy(true);
    setError('');
    void nginxLogs(lines, level).then((result) => {
      if (active) setLog(result);
    }).catch((cause: unknown) => {
      if (active) setError(String(cause));
    }).finally(() => {
      if (active) setBusy(false);
    });
    return () => { active = false; };
  }, [level, lines, refresh]);

  return <section>
    <div className="log-controls mb-3 flex flex-wrap items-center gap-2">
      <span className="select-with-chevron">
        <select aria-label="日志级别" className="control" value={level} onChange={(event) => {
          setLog(undefined);
          setBusy(true);
          setLevel(event.currentTarget.value as LogLevel);
        }}>
          <option value="all">全部级别</option>
          <option value="warning">警告</option>
          <option value="error">错误</option>
        </select>
        <ChevronDown size={13} aria-hidden="true" />
      </span>
      <span className="select-with-chevron">
        <select aria-label="显示行数" className="control" value={lines} onChange={(event) => setLines(Number(event.target.value))}>
          {[50, 100, 500].map((count) => <option key={count} value={count}>最近 {count} 行</option>)}
        </select>
        <ChevronDown size={13} aria-hidden="true" />
      </span>
      <button className="control" disabled={busy} type="button" onClick={() => setRefresh((value) => value + 1)}>刷新日志</button>
    </div>
    {log && <p className="log-path">{log.path}</p>}
    {error ? <p role="alert" className="text-sm text-red-200">{error}</p>
      : <pre aria-busy={busy} className="log-output">{log?.text || (busy ? '正在读取…' : level === 'all' ? '还没有日志' : '近期没有此级别的日志')}</pre>}
  </section>;
}

export function ToolsView({ installation, running, busy, action }: {
  installation?: Installation;
  running: boolean;
  busy: boolean;
  action: (action: ToolAction) => Promise<void>;
}) {
  const [path, setPath] = useState(installation?.executable.path ?? '');
  const [installing, setInstalling] = useState(false);

  function selectNginx(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    void action({ type: 'select_nginx', path: path.trim() });
  }

  async function installNginx() {
    setInstalling(true);
    try { await action({ type: 'install_nginx' }); }
    finally { setInstalling(false); }
  }

  if (!installation) return <section><p className="text-sm text-muted">安装信息暂不可用</p></section>;

  return <div>
    <section className="settings-group">
      <h2>Nginx</h2>
      <form className="flex flex-wrap items-end gap-2" onSubmit={selectNginx}>
        <label className="field settings-path">
          可执行文件绝对路径
          <input value={path} required onChange={(event) => setPath(event.target.value)}
            className="field-input font-mono"
            disabled={busy || running} />
        </label>
        <button type="submit" className="control" disabled={busy || running}>使用此路径</button>
      </form>
      <p className="settings-location">{installation.executable.found ? '使用中' : '未找到'} · {installation.executable.path}</p>
      {!installation.executable.found && (installation.homebrew.found
        ? <button type="button" className="control mt-3" disabled={busy || running} onClick={() => void installNginx()}>{installing ? '正在安装…' : '通过 Homebrew 安装'}</button>
        : <p className="mt-3 text-sm text-muted">安装 Homebrew 后可在这里安装 Nginx。</p>)}
    </section>
    <section className="settings-group">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h2>命令行工具</h2>
          <p className="text-sm text-muted">将 ngxswap 安装到 ~/.local/bin。</p>
        </div>
        <button type="button" className="control" disabled={busy} onClick={() => void action({ type: 'install_cli' })}>安装 CLI</button>
      </div>
    </section>
  </div>;
}
