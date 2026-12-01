import { ChevronDown } from 'lucide-react';
import { useState, type FormEvent, type ReactNode } from 'react';
import { useModalDialog } from './lib/use-modal-dialog';
import { modifiers, routeExpression, type Edit, type Item, type Project, type Route, type Site } from './lib/nginx-api';

const inputClass = 'field-input';

const matcherNames: Record<Route['matcher'], string> = {
  prefix: '普通前缀',
  'preferred-prefix': '优先前缀',
  exact: '精确匹配',
  regex: '正则匹配',
  'regex-ignore-case': '正则忽略大小写',
};

export type Editor =
  | { kind: 'project'; value?: Project }
  | { kind: 'site'; value: Site }
  | { kind: 'site'; value?: never; project: string }
  | { kind: 'route'; site?: string; project: string; value?: Route; defaultDomain?: Site }
  | { kind: 'delete'; item: Item; name?: string };

function itemLabel(item: Item): string {
  if (item.kind === 'project') return item.project;
  if (item.kind === 'site') return item.site;
  return `${item.site} · ${routeExpression(item)}`;
}

function Field({ label, children }: { label: string; children: ReactNode }) {
  return <label className="field">{label}{children}</label>;
}

function EditorDisclosure({ label, configured, children }: {
  label: string;
  configured: boolean;
  children: ReactNode;
}) {
  return <details className="editor-disclosure">
    <summary>
      <ChevronDown size={13} aria-hidden="true" />
      {label}
      {configured && <span className="route-has-directives" role="img" aria-label="已配置" title="已配置" />}
    </summary>
    <div className="mt-2 grid gap-3">{children}</div>
  </details>;
}

export function ConfigEditor({ editor, sites, busy, stale, error, onClose, onSave }: {
  editor: Editor;
  sites: Site[];
  busy: boolean;
  stale: boolean;
  error: string;
  onClose: () => void;
  onSave: (edit: Edit) => Promise<boolean>;
}) {
  const { dialog, close } = useModalDialog(onClose);
  const route = editor.kind === 'route' ? editor.value : undefined;
  const site = editor.kind === 'site' ? editor.value : undefined;
  const compact = editor.kind === 'site' || editor.kind === 'route';
  const sharedDomain = site?.routes.some((route) => route.project_id !== site.project_id);
  const listeners = site?.listen?.length ? site.listen : [String(site?.port ?? 80)];
  const aliases = site?.aliases ?? [];
  const [target, setTarget] = useState(route?.target ?? '');
  const defaultDomain = editor.kind === 'route' ? editor.defaultDomain : undefined;
  const [domain, setDomain] = useState({ name: defaultDomain?.name ?? '', siteId: defaultDomain?.id });
  const findDomain = (name: string) => sites.find((site) => site.name.toLowerCase() === name.trim().toLowerCase());
  const choosingDomain = editor.kind === 'route' && !editor.site;
  const currentDomain = choosingDomain ? findDomain(domain.name) : undefined;
  const newDomain = choosingDomain && domain.name.trim() && !currentDomain;
  const selectionError = choosingDomain && currentDomain?.id !== domain.siteId ? '域名配置已变化，请重新选择或输入域名。' : '';

  const title = editor.kind === 'project' ? (editor.value ? '重命名项目' : '新增项目')
    : editor.kind === 'site' ? (site ? '域名设置' : '新增域名')
    : editor.kind === 'route' ? (route ? '编辑路由' : '新增路由')
    : '删除配置';

  async function save(edit: Edit) {
    if (await onSave(edit)) await close();
  }

  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy || stale || selectionError) return;
    const data = new FormData(event.currentTarget);
    const text = (name: string) => String(data.get(name) ?? '');
    const lines = (name: string) => text(name).split('\n').map((line) => line.trim()).filter(Boolean);
    const directives = lines('directives');
    switch (editor.kind) {
      case 'project':
        void save({ type: 'put_project', project: editor.value?.id, name: text('name').trim() });
        break;
      case 'site': {
        const site = editor.value;
        const projectId = editor.value ? editor.value.project_id : editor.project;
        const listen = lines('listen');
        const port = listen.length === 1 && /^\d+$/.test(listen[0]) ? Number(listen[0]) : 0;
        const certificate = text('certificate').trim();
        const key = text('key').trim();
        void save({ type: 'put_site', project: site ? undefined : projectId, previous: site?.name, create_only: !site, site: {
          name: text('name').trim(), project_id: projectId, port, listen: port ? [] : listen, aliases: lines('aliases'),
          tls: certificate || key ? { certificate, key } : undefined,
          advanced: text('advanced').trim(), enabled: site?.enabled ?? true, directives, routes: [],
        } });
        break;
      }
      case 'route':
        void save({ type: 'put_route', site: editor.site ?? domain.name.trim(), create_only: !route,
          project: editor.project, new_site_port: newDomain ? Number(text('port')) : undefined,
          previous: route && { matcher: route.matcher, pattern: route.pattern },
          route: { project_id: editor.project, matcher: text('matcher') as Route['matcher'], pattern: text('pattern'), target: target.trim(), advanced: text('advanced').trim(), enabled: route?.enabled ?? true, directives },
        });
        break;
      case 'delete': void save({ type: 'delete', item: editor.item }); break;
    }
  }

  const directivesField = (
    <Field label="附加 Nginx 指令，每行一条">
      <textarea name="directives" className={`${inputClass} font-mono`} rows={3} defaultValue={(site?.directives ?? route?.directives ?? []).join('\n')} />
    </Field>
  );

  return (
    <dialog
      ref={dialog}
      aria-labelledby="editor-title"
      className={compact ? 'app-dialog compact-dialog' : 'app-dialog'}
      onCancel={(event) => { event.preventDefault(); if (!busy) void close(); }}
    >
      <form onSubmit={submit}>
        <header className="dialog-heading">
          <h2 id="editor-title">{title}</h2>
          {editor.kind === 'route' && editor.site && <p className="dialog-context">{editor.site}</p>}
          {sharedDomain && <p className="dialog-context">这里的设置会作用于此域名下的所有项目路由。</p>}
        </header>
        <fieldset className="editor-fields" disabled={busy}>
          {editor.kind === 'project' && <Field label="项目名称">
            <input name="name" className={inputClass} defaultValue={editor.value?.name} required />
          </Field>}
          {editor.kind === 'site' && (
            <>
              <div className="site-address-fields">
                <Field label="域名">
                  <input name="name" className={`${inputClass} font-mono`} defaultValue={site?.name} required placeholder="dev.example.test" />
                </Field>
                <Field label="监听，每行一项">
                  <textarea name="listen" className={`${inputClass} font-mono resize-y`} rows={Math.min(listeners.length, 3)}
                    required defaultValue={listeners.join('\n')} placeholder="8443 ssl" />
                </Field>
              </div>
              <Field label="别名，每行一个">
                <textarea name="aliases" className={`${inputClass} font-mono resize-y`} rows={Math.min(Math.max(aliases.length, 1), 3)}
                  defaultValue={aliases.join('\n')} placeholder="*.dev.example.test" />
              </Field>
              <EditorDisclosure label="HTTPS 证书" configured={Boolean(site?.tls)}>
                <Field label="证书绝对路径"><input name="certificate" className={`${inputClass} font-mono`} defaultValue={site?.tls?.certificate} /></Field>
                <Field label="私钥绝对路径"><input name="key" className={`${inputClass} font-mono`} defaultValue={site?.tls?.key} /></Field>
              </EditorDisclosure>
            </>
          )}
          {editor.kind === 'route' && (
            <>
              {!editor.site && <div className="route-domain-fields" data-port={Boolean(newDomain) || undefined}>
                <Field label="域名">
                  <input className={inputClass} list="known-domains" value={domain.name} required
                    onChange={(event) => {
                      const name = event.target.value;
                      setDomain({ name, siteId: findDomain(name)?.id });
                    }} placeholder="dev.example.test" autoCapitalize="off" />
                  <datalist id="known-domains">{sites.map((site) => <option value={site.name} key={site.name} />)}</datalist>
                </Field>
                {newDomain && <Field label="监听端口">
                  <input name="port" className={inputClass} type="number" min={1} max={65535} required defaultValue={80} />
                </Field>}
              </div>}
              <div className="route-match-fields">
                <Field label="匹配方式">
                  <span className="select-with-chevron">
                    <select name="matcher" className={inputClass} defaultValue={route?.matcher ?? 'prefix'}>
                      {Object.entries(modifiers).map(([key, modifier]) => (
                        <option key={key} value={key}>
                          {matcherNames[key as Route['matcher']]}{modifier && ` (${modifier.trim()})`}
                        </option>
                      ))}
                    </select>
                    <ChevronDown size={13} aria-hidden="true" />
                  </span>
                </Field>
                <Field label="路径或表达式">
                  <input name="pattern" className={`${inputClass} font-mono`} required defaultValue={route?.pattern ?? '/'} />
                </Field>
              </div>
            </>
          )}
          {editor.kind === 'route' && (
            <Field label="代理目标">
              <input className={`${inputClass} font-mono`} type="url" required value={target} onChange={(event) => setTarget(event.target.value)} placeholder="http://127.0.0.1:9080" />
            </Field>
          )}
          {compact && (
            <EditorDisclosure label="高级选项" configured={Boolean((site ?? route)?.directives.length || (site ?? route)?.advanced)}>
              {directivesField}
              <Field label="Nginx 指令和嵌套块，保留分号和花括号">
                <textarea name="advanced" className={`${inputClass} font-mono`} rows={5} defaultValue={site?.advanced ?? route?.advanced} />
              </Field>
            </EditorDisclosure>
          )}
          {editor.kind === 'delete' && <p className="dialog-context">
            {editor.name ?? itemLabel(editor.item)}
            {editor.item.kind === 'project' && '的路由和独占域名将被删除。'}
            {editor.item.kind === 'site' && '及其所有路由'}
          </p>}
          {stale ? <p role="alert" className="text-sm text-red-200">本次操作涉及的配置已变化。当前输入已保留，可以复制后关闭并重新编辑。</p>
            : selectionError ? <p role="alert" className="form-error">{selectionError}</p>
            : error && <pre role="alert" className="form-error">{error}</pre>}
        </fieldset>
        <footer className="dialog-actions">
          <button type="button" className="control" disabled={busy} onClick={close}>取消</button>
          <button type="submit" className={editor.kind === 'delete' ? 'control destructive' : 'control primary'} disabled={busy || stale || Boolean(selectionError)}>
            {editor.kind === 'delete' ? '删除' : busy ? '正在保存…' : '保存'}
          </button>
        </footer>
      </form>
    </dialog>
  );
}
