import {
  closestCenter, defaultDropAnimationSideEffects, DndContext, DragOverlay, KeyboardSensor, PointerSensor,
  useSensor, useSensors, type DragEndEvent, type Modifier,
} from '@dnd-kit/core';
import { arrayMove, SortableContext, sortableKeyboardCoordinates, useSortable, verticalListSortingStrategy } from '@dnd-kit/sortable';
import { CSS } from '@dnd-kit/utilities';
import { useId, useState, type HTMLAttributes, type ReactNode } from 'react';
import { createPortal } from 'react-dom';

export function SortableList<T>({ items, itemId, revision, disabled, onMove, children, className, as: Tag = 'div' }: {
  items: T[];
  itemId: (item: T) => string;
  revision: number | undefined;
  disabled: boolean;
  onMove: (item: T, position: number) => Promise<void>;
  children: (item: T, disabled: boolean, overlay?: boolean) => ReactNode;
  className?: string;
  as?: 'div' | 'ul';
}) {
  const id = useId();
  const [active, setActive] = useState<{ id: string; revision: number | undefined }>();
  const [pending, setPending] = useState<{ items: T[]; revision: number | undefined }>();
  const displayed = pending && pending.revision === revision ? pending.items : items;
  const ids = displayed.map(itemId);
  const activeItem = active && displayed.find((item) => itemId(item) === active.id);
  const listDisabled = disabled || !!pending || items.length < 2;
  const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 6 } }),
    useSensor(KeyboardSensor, {
      coordinateGetter: sortableKeyboardCoordinates,
      keyboardCodes: { start: ['Space'], end: ['Space', 'Enter'], cancel: ['Escape'] },
    }),
  );

  function drop({ active: dragged, over }: DragEndEvent) {
    setActive(undefined);
    if (!active || active.revision !== revision || listDisabled || !over || dragged.id === over.id) return;
    const from = ids.indexOf(String(dragged.id));
    const to = ids.indexOf(String(over.id));
    if (from < 0 || to < 0) return;
    setPending({ items: arrayMove(displayed, from, to), revision });
    void onMove(displayed[from], to + 1).finally(() => setPending(undefined));
  }

  return <DndContext id={id} sensors={sensors} collisionDetection={closestCenter}
    modifiers={verticalOnly}
    accessibility={{ screenReaderInstructions: { draggable: '按空格键开始排序，用上下方向键移动，按空格键或回车键放下，按退出键取消。' }, announcements: {
      onDragStart: () => '已拿起',
      onDragOver: ({ over }) => over ? '当前位置 ' + (ids.indexOf(String(over.id)) + 1) : '已离开列表',
      onDragEnd: ({ over }) => over ? '已放下' : '排序已取消',
      onDragCancel: () => '排序已取消',
    } }}
    onDragStart={({ active }) => setActive({ id: String(active.id), revision })}
    onDragCancel={() => setActive(undefined)} onDragEnd={drop}>
    <SortableContext items={ids} strategy={verticalListSortingStrategy}>
      <Tag className={className}>{displayed.map((item) => children(item, listDisabled))}</Tag>
    </SortableContext>
    {createPortal(
      <DragOverlay className="sort-overlay" dropAnimation={reducedMotion ? null : dropAnimation}>
        {activeItem && <div inert aria-hidden="true">{children(activeItem, true, true)}</div>}
      </DragOverlay>, document.body)}
  </DndContext>;
}

const easing = 'cubic-bezier(.2,.8,.2,1)';
const dropAnimation = {
  duration: 220,
  easing,
  sideEffects: defaultDropAnimationSideEffects({ styles: { active: { opacity: '0' } } }),
};
const verticalOnly: Modifier[] = [({ transform }) => ({ ...transform, x: 0 })];

export function SortableItem({ overlay, ...props }: HTMLAttributes<HTMLElement> & {
  id: string;
  disabled: boolean;
  label: string;
  overlay?: boolean;
  as?: 'div' | 'section' | 'li';
}) {
  if (overlay) {
    const { id, label, disabled, as: Tag = 'div', onContextMenu, onKeyDown, ...presentation } = props;
    return <Tag {...presentation} />;
  }
  return <SortableSource {...props} />;
}

function SortableSource({ id, disabled, label, as: Tag = 'div', children, ...props }: HTMLAttributes<HTMLElement> & {
  id: string;
  disabled: boolean;
  label: string;
  as?: 'div' | 'section' | 'li';
}) {
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({
    id, disabled, attributes: { role: 'group', roleDescription: '可排序' }, transition: { duration: 220, easing },
  });
  return <Tag {...props} ref={setNodeRef}
    {...(!disabled ? attributes : { tabIndex: props.tabIndex })} aria-label={label}
    data-sortable={!disabled || undefined} data-dragging={isDragging || undefined}
    style={{ transform: CSS.Translate.toString(transform), transition }}
    onPointerDown={(event) => {
      const excluded = event.target instanceof Element && event.target.closest('[data-no-sort]');
      if (excluded && event.currentTarget.contains(excluded)) return;
      listeners?.onPointerDown?.(event);
    }}
    onKeyDown={(event) => {
      props.onKeyDown?.(event);
      if (!event.defaultPrevented && event.target === event.currentTarget) listeners?.onKeyDown?.(event);
    }}>
    {children}
  </Tag>;
}
