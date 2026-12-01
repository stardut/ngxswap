import { ArrowRight, Pencil, Plus, Trash2 } from 'lucide-react';
import { Fragment, useState } from 'react';
import { ActionMenuPanel } from './ActionMenu';
import type { Editor } from './ConfigEditor';
import { SortableItem, SortableList } from './SortableList';
import { modifiers, routeExpression, type Configuration, type Edit, type Project, type Route, type Site } from './lib/nginx-api';

type Actions = {
  busy: boolean;
  open: (editor: Editor) => void;
  edit: (action: Edit) => Promise<void>;
};

function domainsFor(sites: Site[], project: Project) {
  const order = project.domain_order ?? [];
  const positions = new Map(order.map((id, index) => [id, index]));
  return sites.flatMap((site) => {
    const routes = site.routes.filter((route) => route.project_id === project.id);
    return routes.length || site.project_id === project.id ? [{ site, routes }] : [];
  }).sort((a, b) => (positions.get(siteId(a.site)) ?? order.length) - (positions.get(siteId(b.site)) ?? order.length));
}

const siteId = (site: Site) => site.id ?? site.name;
const routeId = (route: Route) => route.id ?? routeExpression(route);

export function ProjectsView({ config, selected, select, busy, open, edit }: Actions & {
  config?: Configuration;
  selected?: string;
  select: (id: string) => void;
}) {
  const [menu, setMenu] = useState<{ projectId: string; anchor: HTMLElement; point: { x: number; y: number } }>();
  const projects = config?.projects ?? [];
  const sites = config?.sites ?? [];
  const revision = config?.revision;
  const project = projects.find(({ id }) => id === selected) ?? projects[0];
  const domains = project ? domainsFor(sites, project) : [];
  const ready = Boolean(config);
  const menuProject = menu && projects.find((item) => item.id === menu.projectId);
  const addDomain = project && <button type="button" className="control add-domain-button" disabled={busy}
    onClick={() => open({ kind: 'site', project: project.id })}><Plus size={15} />新增域名</button>;

  return (
    <div className="workspace">
      <nav aria-label="项目列表" className="project-sidebar">
        <div className="sidebar-tools section-bar">
          <h2>项目 <span className="section-count">{projects.length}</span></h2>
          <button type="button" className="icon-button" aria-label="新增项目" title="新增项目"
            disabled={busy || !ready} onClick={() => open({ kind: 'project' })}><Plus size={17} /></button>
        </div>
        <SortableList className="project-list" items={projects} itemId={(item) => item.id} revision={revision} disabled={busy}
          onMove={(item, position) => edit({ type: 'move', item: { kind: 'project', project: item.id }, position })}>
          {(item, disabled, overlay) => {
            const current = item.id === project?.id;
            return <SortableItem key={item.id} id={item.id} className="project-row" label={item.name}
              disabled={disabled} overlay={overlay} data-current={current || undefined}
              onContextMenu={(event) => {
                event.preventDefault();
                if (!busy) {
                  setMenu({ projectId: item.id, anchor: event.currentTarget.querySelector('button')!,
                    point: { x: event.clientX, y: event.clientY } });
                }
              }}
              onKeyDown={(event) => {
                if (busy || !(event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10'))) return;
                event.preventDefault();
                const anchor = event.currentTarget.querySelector('button')!;
                const rect = anchor.getBoundingClientRect();
                setMenu({ projectId: item.id, anchor, point: { x: rect.left + 8, y: rect.bottom } });
              }}>
              <button type="button" className="project-choice" title={item.name}
                aria-current={current || undefined} aria-keyshortcuts="Shift+F10" onClick={() => select(item.id)}>
                <span className="project-name">{item.name}</span>
              </button>
              <ConfigSwitch label={'项目 ' + item.name} checked={item.enabled} busy={busy}
                onToggle={() => edit({ type: 'enable', item: { kind: 'project', project: item.id }, enabled: !item.enabled })} />
            </SortableItem>;
          }}
        </SortableList>
        {menu && menuProject && !busy && <ActionMenuPanel label={menuProject.name} anchor={menu.anchor}
          point={menu.point} onClose={() => setMenu(undefined)}>
          <button type="button" onClick={() => open({ kind: 'project', value: menuProject })}>重命名项目</button>
          <button type="button" className="danger-text" onClick={() => open({
            kind: 'delete', item: { kind: 'project', project: menuProject.id }, name: menuProject.name,
          })}>删除项目</button>
        </ActionMenuPanel>}
      </nav>
      <main className="detail-pane" key={project?.id}>
        {project && domains.length
          ? <>
            <SortableList className="detail-content domain-list" items={domains} itemId={({ site }) => siteId(site)}
              revision={revision} disabled={busy} onMove={({ site }, position) => edit({ type: 'move_domain', project: project.id, site: site.name, position })}>
              {({ site, routes }, disabled, overlay) => <DomainGroup key={siteId(site)} site={site} routes={routes}
                project={project} busy={busy} open={open} edit={edit} revision={revision} disabled={disabled} overlay={overlay} />}
            </SortableList>
            <div className="detail-content domain-list-actions">{addDomain}</div>
          </>
          : <div className="empty-state">
            <h1>{!ready ? (busy ? '正在读取配置…' : '配置暂不可用') : project ? '还没有域名' : '还没有项目'}</h1>
            {project ? <div className="button-group">
              {addDomain}
              <button type="button" className="control" disabled={busy}
                onClick={() => open({ kind: 'route', project: project.id })}><Plus size={15} />新增路由</button>
            </div> : ready && <button type="button" className="control" disabled={busy}
              onClick={() => open({ kind: 'project' })}><Plus size={15} />新增项目</button>}
          </div>}
      </main>
    </div>
  );
}

function DomainGroup({ site, routes, project, busy, open, edit, revision, disabled, overlay }: Actions & {
  site: Site;
  routes: Route[];
  project: Project;
  revision?: number;
  disabled: boolean;
  overlay?: boolean;
}) {
  const parentOff = !project.enabled ? '项目已停用' : !site.enabled ? '域名已停用' : undefined;
  const listeners = site.listen?.length ? site.listen : [String(site.port)];

  return <SortableItem as="section" id={siteId(site)} className="domain-group" label={site.name} disabled={disabled} overlay={overlay}>
    <header className="section-bar routes-bar">
      <div className="domain-heading">
        <h2>{site.name}</h2>
        <span className="domain-metadata" title="监听地址">{listeners.join(' · ')}</span>
        {site.tls && <span className="domain-metadata">HTTPS</span>}
        {!site.enabled && <span className="domain-metadata">已停用</span>}
      </div>
      <div className="button-group domain-actions" data-no-sort>
        <button type="button" className="icon-button" aria-label={'域名设置 ' + site.name} title="域名设置"
          disabled={busy} onClick={() => open({ kind: 'site', value: site })}><Pencil size={14} /></button>
        <button type="button" className="icon-button" aria-label={'新增路由 ' + site.name} title="新增路由"
          disabled={busy} onClick={() => open({ kind: 'route', defaultDomain: site, project: project.id })}><Plus size={17} /></button>
      </div>
    </header>
    <div className="domain-routes" data-no-sort>
      {routes.length ? overlay
        ? <ul>{routes.map((route) => <RouteRow key={routeId(route)} route={route} site={site} project={project}
          parentOff={parentOff} busy={busy} open={open} edit={edit} disabled overlay />)}</ul>
        : <SortableList as="ul" items={routes} itemId={routeId} revision={revision} disabled={busy}
          onMove={(route, position) => edit({
            type: 'move_project_route',
            route: { kind: 'route', site: site.name, matcher: route.matcher, pattern: route.pattern },
            position,
          })}>
          {(route, disabled, overlay) => <RouteRow key={routeId(route)} route={route} site={site} project={project}
            parentOff={parentOff} busy={busy} open={open} edit={edit} disabled={disabled} overlay={overlay} />}
        </SortableList>
        : <div className="routes-empty">还没有路由</div>}
    </div>
  </SortableItem>;
}

function RouteRow({ route, site, project, parentOff, busy, open, edit, disabled, overlay }: Actions & {
  route: Route;
  site: Site;
  project: Project;
  parentOff?: string;
  disabled: boolean;
  overlay?: boolean;
}) {
  const item = { kind: 'route', site: site.name, matcher: route.matcher, pattern: route.pattern } as const;
  const name = routeExpression(route);
  const matcher = modifiers[route.matcher].trim();
  const notes = [route.directives.length > 0 && `${route.directives.length} 条指令`, route.advanced && '高级片段'].filter(Boolean).join(' · ');
  const description = [route.target, notes].filter(Boolean).join(' · ');
  return <SortableItem id={routeId(route)} label={name} as="li" disabled={disabled} overlay={overlay}
    className="route-row" data-disabled={!route.enabled || Boolean(parentOff) || undefined}>
    <button type="button" className="route-edit" title={name + ' · ' + description}
      disabled={busy} aria-label={'编辑路由 ' + name} aria-description={description}
      onClick={() => open({ kind: 'route', site: site.name, project: project.id, value: route })}>
      <span className="route-match">
        {matcher && <code className="route-modifier">{matcher}</code>}
        <code className="route-text">{route.pattern}</code>
        {notes && <span className="route-has-directives" aria-hidden="true" />}
      </span>
      <span className="route-target">
        <ArrowRight size={13} aria-hidden="true" />
        <code className="route-text">{route.target.split(/([./]+)/).map((part, index) =>
          index % 2 === 1 ? <Fragment key={index}>{part}<wbr /></Fragment> : part)}</code>
      </span>
    </button>
    <div className="route-controls" data-no-sort>
      <ConfigSwitch label={site.name + ' · ' + name} checked={route.enabled} busy={busy} parentOff={parentOff}
        onToggle={() => edit({ type: 'enable', item, enabled: !route.enabled })} />
      <button type="button" className="icon-button" title="删除路由" aria-label={'删除路由 ' + name}
        disabled={busy} onClick={() => open({ kind: 'delete', item })}><Trash2 size={15} /></button>
    </div>
  </SortableItem>;
}

function ConfigSwitch({ label, checked, busy, onToggle, parentOff }: {
  label: string;
  checked: boolean;
  busy: boolean;
  onToggle: () => void;
  parentOff?: string;
}) {
  const status = checked ? '已启用' : '已停用';
  return <button type="button" role="switch" className="config-switch" data-no-sort
    aria-label={label} aria-checked={checked} aria-description={parentOff}
    title={parentOff ?? status} data-parent-off={Boolean(parentOff) || undefined}
    disabled={busy} onClick={onToggle}>
    <span className="switch-track" aria-hidden="true" />
  </button>;
}
