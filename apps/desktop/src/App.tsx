import { CircleAlert, FileText, Settings2, X } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import brandMark from './assets/brand-mark.png';
import { AppUpdateSettings } from './AppUpdateSettings';
import { ConfigEditor, type Editor } from './ConfigEditor';
import { ProjectsView } from './ConfigurationViews';
import { EnvironmentDialog, LogsView, ToolsView } from './EnvironmentViews';
import {
  changeService, configureTools, detectInstallation, editConfig, listenForConfigChanges, readConfig, serviceStatus, watchConfig,
  type Edit, type Installation, type Configuration, type ServiceStatus, type ToolAction,
} from './lib/nginx-api';

type View = { installation?: Installation; config?: Configuration; service?: ServiceStatus };
type EditorSession = { value: Editor; model: Configuration };

async function readWorkspace() {
  const [installation, configuration, service] = await Promise.allSettled([
    detectInstallation(), readConfig(), serviceStatus(),
  ]);
  const view: View = {
    installation: installation.status === 'fulfilled' ? installation.value : undefined,
    config: configuration.status === 'fulfilled' ? configuration.value : undefined,
    service: service.status === 'fulfilled' ? service.value : undefined,
  };
  const errors = [installation, configuration, service].flatMap(
    (result) => result.status === 'rejected' ? [String(result.reason)] : [],
  );
  return { view, errors };
}

function editorTarget(editor: Editor, model: Configuration): unknown {
  const site = (name: string) => model.sites.find((item) => item.name === name);
  const route = (name: string, match: { matcher: string; pattern: string }) =>
    site(name)?.routes.find((item) => item.matcher === match.matcher && item.pattern === match.pattern);
  const project = (id?: string) => model.projects?.find((item) => item.id === id);
  switch (editor.kind) {
    case 'project': return project(editor.value?.id);
    case 'site': {
      if (!editor.value) return project(editor.project)?.id;
      const current = site(editor.value.name);
      if (!current) return undefined;
      const { routes, ...settings } = current;
      return settings;
    }
    case 'route': return editor.site && editor.value
      ? route(editor.site, editor.value)
      : [editor.site ? site(editor.site)?.id : undefined, project(editor.project)?.id];
    case 'delete': {
      const item = editor.item;
      if (item.kind === 'project') return {
        project: project(item.project),
        sites: model.sites.filter((site) => site.project_id === item.project
          || site.routes.some((route) => route.project_id === item.project)),
      };
      if (item.kind === 'site') return site(item.site);
      return route(item.site, item);
    }
  }
}

export function App() {
  const [view, setView] = useState<View>();
  const [selectedProject, setSelectedProject] = useState<string>();
  const [panel, setPanel] = useState<'logs' | 'tools'>();
  const [editor, setEditor] = useState<EditorSession>();
  const [busy, setBusy] = useState(true);
  const [error, setError] = useState('');
  const [syncError, setSyncError] = useState('');
  const [settingsMessage, setSettingsMessage] = useState('');
  const [watchError, setWatchError] = useState('');
  const [refreshRequest, setRefreshRequest] = useState(0);
  const completedRefresh = useRef(0);
  async function perform(action?: () => Promise<unknown>) {
    setBusy(true);
    setError('');
    setSyncError('');
    const errors: string[] = [];
    let completed = true;
    try {
      await action?.();
    } catch (cause) {
      completed = false;
      errors.push(String(cause));
    }
    const refreshed = await readWorkspace();
    setView(refreshed.view);
    setError(errors.join('\n'));
    setSyncError(refreshed.errors.join('\n'));
    setBusy(false);
    return { completed, view: refreshed.view };
  }

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    const refresh = () => setRefreshRequest((request) => request + 1);

    async function subscribe() {
      try {
        const stop = await listenForConfigChanges((error) => {
          if (!active) return;
          setWatchError(error ? '无法监听配置变更：' + error : '');
          if (!error) refresh();
        });
        if (!active) {
          stop();
          return;
        }
        unlisten = stop;
        await watchConfig();
      } catch (cause) {
        if (active) setWatchError('无法监听配置变更：' + String(cause));
      }
      if (active) void perform();
    }

    window.addEventListener('focus', refresh);
    void subscribe();
    return () => {
      active = false;
      unlisten?.();
      window.removeEventListener('focus', refresh);
    };
  }, []);

  useEffect(() => {
    if (busy || refreshRequest === completedRefresh.current) return;
    let active = true;
    void readWorkspace().then(({ view, errors }) => {
      if (!active) return;
      completedRefresh.current = refreshRequest;
      setView(view);
      setSyncError(errors.join('\n'));
    });
    return () => { active = false; };
  }, [busy, refreshRequest]);

  const config = view?.config;
  const executable = view?.installation?.executable;
  const service = view?.service;
  const running = service?.pid != null;
  const serviceState = service ? (running ? 'running' : 'stopped') : 'unknown';
  const serviceLabel = service ? (running ? '运行中' : '已停止') : (busy ? '读取中' : '状态未知');
  const canStart = config && executable?.found && view?.installation?.model.found;
  const canToggleService = service && !busy && (running || canStart);
  const serviceHint = canToggleService
    ? `${serviceLabel}，点击${running ? '停止' : '启动'} Nginx`
    : serviceLabel;
  const visibleError = error || syncError || watchError;
  const staleEditor = Boolean(editor && config && editor.model.revision !== config.revision);

  useEffect(() => {
    if (!editor || !config || !staleEditor) return;
    if (JSON.stringify(editorTarget(editor.value, editor.model)) === JSON.stringify(editorTarget(editor.value, config))) {
      setEditor({ ...editor, model: config });
    }
  }, [editor, config, staleEditor]);

  const projects = config?.projects;
  useEffect(() => {
    if (!projects) return;
    setSelectedProject((selected) => projects.some(({ id }) => id === selected)
      ? selected
      : projects[0]?.id);
  }, [projects]);

  function openEditor(value: Editor) {
    if (!config) return;
    setError('');
    setEditor({ value, model: config });
  }

  async function saveConfig(edit: Edit, revision: number) {
    const result = await perform(() => editConfig(revision, edit));
    if (result.completed) {
      if (edit.type === 'put_project' && !edit.project) {
        setSelectedProject(result.view.config?.projects?.find((project) => project.name === edit.name)?.id);
      }
    }
    return result.completed;
  }

  async function runTool(action: ToolAction) {
    setSettingsMessage('');
    await perform(async () => {
      const path = await configureTools(action);
      setSettingsMessage(action.type === 'install_cli' ? `CLI 已安装到 ${path}` : `使用 Nginx · ${path}`);
    });
  }

  function toggleService() {
    return perform(() => changeService({ type: running ? 'stop' : 'start' }));
  }

  return (
    <div className="app-shell">
      <header className="app-header">
        <div className="window-title" data-tauri-drag-region="deep">
          <img src={brandMark} alt="" width={22} height={22} draggable={false} />
          <span>NgxSwap</span>
        </div>
        <div className="app-toolbar">
          <button type="button" className="control service-toggle" aria-pressed={service ? running : undefined}
            title={serviceHint} disabled={!canToggleService} onClick={() => void toggleService()}>
            Nginx
            <span className="service-indicator" data-state={serviceState} aria-hidden="true" />
          </button>
          <div className="toolbar-actions">
            <button type="button" className="control toolbar-command" aria-haspopup="dialog"
              onClick={() => setPanel('logs')}><FileText size={14} aria-hidden="true" />Nginx 日志</button>
            <button type="button" className="control toolbar-command" aria-haspopup="dialog"
              onClick={() => { setError(''); setSettingsMessage(''); setPanel('tools'); }}>
              <Settings2 size={14} aria-hidden="true" />设置
            </button>
          </div>
        </div>
      </header>

      <ProjectsView config={config} selected={selectedProject} select={setSelectedProject} busy={busy} open={openEditor}
        edit={async (edit) => { if (config) await saveConfig(edit, config.revision); }} />

      {visibleError && !editor && panel !== 'tools' && <section role="alert" className="workspace-error">
        <CircleAlert size={17} aria-hidden="true" />
        <pre>{visibleError}</pre>
        <button type="button" className="icon-button" title="关闭提示" aria-label="关闭提示" onClick={() => { setError(''); setSyncError(''); setWatchError(''); }}><X size={16} /></button>
      </section>}
      {panel && <EnvironmentDialog
        title={panel === 'logs' ? 'Nginx 日志' : '设置'} wide={panel === 'logs'} onClose={() => setPanel(undefined)}>
        {panel === 'logs' ? <LogsView />
          : <>
            <ToolsView key={view?.installation?.executable.path} installation={view?.installation} running={running} busy={busy} action={runTool} />
            <AppUpdateSettings busy={busy} />
            {visibleError ? <pre className="form-error settings-feedback" role="alert">{visibleError}</pre>
              : settingsMessage && <p className="settings-feedback" role="status">{settingsMessage}</p>}
          </>}
      </EnvironmentDialog>}
      {editor && <ConfigEditor editor={editor.value} sites={config?.sites ?? []} busy={busy} stale={staleEditor} error={visibleError} onClose={() => { setEditor(undefined); setError(''); }} onSave={(edit) => saveConfig(edit, editor.model.revision)} />}
    </div>
  );
}
