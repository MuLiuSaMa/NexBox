"use client";

import {
  useCallback,
  useEffect,
  useRef,
  type MouseEvent as ReactMouseEvent,
  type PointerEvent as ReactPointerEvent,
  type RefObject,
} from "react";

const ACTIVE_CLASS = "drag-scroll-active";
/** 滚轮平滑跟随时间常数（ms）：越大越绵长，越小越跟手 */
const WHEEL_SMOOTH_TAU = 95;
/** 滚轮增量系数：保持与系统滚动距离基本一致，略加一点惯性 */
const WHEEL_DELTA_SCALE = 1.08;
/** 拖拽跟手时间常数（ms）：略大于 0 可抹平指针抖动，又不失跟手感 */
const DRAG_FOLLOW_TAU = 14;
/** 松手惯性时间常数（ms）：总滑行距离 ≈ 松手速度 × 该值 */
const FLING_TAU = 260;
/** 触发惯性的最小松手速度（px/ms）与最大速度上限 */
const MIN_FLING_VELOCITY = 0.25;
const MAX_FLING_VELOCITY = 6;
/** 速度采样窗口（ms） */
const VELOCITY_WINDOW = 100;
/** 松手前停顿超过该时长则视为无速度（ms） */
const VELOCITY_IDLE_GAP = 80;

export type DragScrollAxis = "y" | "x";

interface ScrollAnim {
  el: HTMLElement;
  axis: DragScrollAxis;
  rafId: number | null;
  current: number;
  target: number;
  lastTime: number;
  tau: number;
}

function scrollMax(el: HTMLElement, axis: DragScrollAxis): number {
  const content = axis === "x" ? el.scrollWidth : el.scrollHeight;
  const viewport = axis === "x" ? el.clientWidth : el.clientHeight;
  return Math.max(0, content - viewport);
}

function scrollPos(el: HTMLElement, axis: DragScrollAxis): number {
  return axis === "x" ? el.scrollLeft : el.scrollTop;
}

function setScrollPos(el: HTMLElement, value: number, axis: DragScrollAxis) {
  if (axis === "x") el.scrollLeft = value;
  else el.scrollTop = value;
}

function axisCoord(ev: { clientX: number; clientY: number }, axis: DragScrollAxis): number {
  return axis === "x" ? ev.clientX : ev.clientY;
}

export interface DragScrollHandlers<T extends HTMLElement = HTMLElement> {
  onPointerDown: (e: ReactPointerEvent<T>) => void;
  onClickCapture: (e: ReactMouseEvent<T>) => void;
}

/**
 * 列表的鼠标交互增强（类手机滚动体验）：
 * 1. 滚轮/触控板平滑滚动：累积目标位置 + 指数缓动，不再一格一格生硬跳动；
 * 2. 鼠标左键按住拖拽滚动：拖动时跟手并抹平抖动，松手后按速度惯性滑行减速；
 * 3. 移动超过 threshold 才进入拖拽，普通点击不受影响；拖拽后吞掉一次 click。
 *
 * `axis` 选择滚动方向：默认纵向列表；`"x"` 用于横向页签/标签条（竖向滚轮也映射为横向滚动，
 * 触控板横向滑动用 deltaX）。
 *
 * 仅响应鼠标左键与滚轮；触摸屏交给原生触摸滚动；
 * 目标元素或其祖先带 `data-drag-scroll-ignore` 时不启动拖拽；
 * 拖拽期间给 <html> 加 `drag-scroll-active` 类（全局抓手光标 + 禁止选中文本）。
 */
export function useDragScroll<T extends HTMLElement>(
  ref: RefObject<T | null>,
  enabled = true,
  threshold = 4,
  axis: DragScrollAxis = "y",
): DragScrollHandlers<T> {
  const cleanupRef = useRef<(() => void) | null>(null);
  const suppressClickRef = useRef(false);
  const suppressTimerRef = useRef<number | null>(null);

  // 统一滚动动画状态（滚轮缓动 / 拖拽跟随 / 松手惯性共用一套 rAF）
  const animRef = useRef<ScrollAnim | null>(null);
  const draggingRef = useRef(false);
  const attachedElRef = useRef<HTMLElement | null>(null);
  const attachedEnabledRef = useRef(false);
  const detachRef = useRef<(() => void) | null>(null);

  const stopAnim = useCallback(() => {
    const a = animRef.current;
    if (!a) return;
    if (a.rafId != null) cancelAnimationFrame(a.rafId);
    a.rafId = null;
    animRef.current = null;
  }, []);

  const stepAnim = useCallback((now: number) => {
    const a = animRef.current;
    if (!a) return;
    const dt = Math.min(64, Math.max(1, now - a.lastTime));
    a.lastTime = now;
    const max = scrollMax(a.el, a.axis);
    a.target = Math.max(0, Math.min(max, a.target));
    // 指数逼近目标：帧率无关。速度 = (target - current) / tau，
    // 因此拖拽松手时把 target 设为 current + v * tau 即可无缝接上惯性滑行。
    const alpha = 1 - Math.exp(-dt / a.tau);
    a.current += (a.target - a.current) * alpha;
    if (Math.abs(a.target - a.current) < 0.4) {
      setScrollPos(a.el, a.target, a.axis);
      a.current = a.target;
      a.rafId = null;
      animRef.current = null;
      return;
    }
    setScrollPos(a.el, a.current, a.axis);
    a.rafId = requestAnimationFrame(stepAnim);
  }, []);

  const runAnim = useCallback((el: HTMLElement, target: number, tau: number, animAxis: DragScrollAxis) => {
    const now = performance.now();
    const existing = animRef.current;
    if (existing && existing.el === el) {
      existing.target = target;
      existing.tau = tau;
      existing.axis = animAxis;
      if (existing.rafId == null) {
        existing.lastTime = now;
        existing.rafId = requestAnimationFrame(stepAnim);
      }
    } else {
      animRef.current = {
        el,
        axis: animAxis,
        rafId: requestAnimationFrame(stepAnim),
        current: scrollPos(el, animAxis),
        target,
        lastTime: now,
        tau,
      };
    }
  }, [stepAnim]);

  // 把原生非 passive 的 wheel 监听挂到实际滚动容器上（ref 可能随条件渲染稍后才出现，
  // 所以每次渲染后检查一次元素是否变化；React 的 onWheel 是 passive 的无法 preventDefault）
  useEffect(() => {
    const el = ref.current;
    if (attachedElRef.current === el && attachedEnabledRef.current === enabled) return;

    detachRef.current?.();
    detachRef.current = null;
    stopAnim();
    attachedElRef.current = el;
    attachedEnabledRef.current = enabled;
    if (!el || !enabled) return;

    const onWheel = (ev: WheelEvent) => {
      if (ev.ctrlKey || draggingRef.current) return;
      let delta: number;
      if (axis === "x") {
        // 横向容器：竖向滚轮也映射为横向滚动，触控板横向滑动用 deltaX
        delta = Math.abs(ev.deltaX) > Math.abs(ev.deltaY) ? ev.deltaX : ev.deltaY;
      } else {
        if (ev.deltaY === 0 || Math.abs(ev.deltaX) > Math.abs(ev.deltaY)) return;
        delta = ev.deltaY;
      }
      if (delta === 0) return;
      const max = scrollMax(el, axis);
      if (max <= 0) return;

      if (ev.deltaMode === 1) delta *= 40; // 行模式
      else if (ev.deltaMode === 2) delta *= axis === "x" ? el.clientWidth : el.clientHeight; // 页模式

      const active = animRef.current && animRef.current.el === el ? animRef.current : null;
      const base = active ? active.target : scrollPos(el, axis);
      const next = Math.max(0, Math.min(max, base + delta * WHEEL_DELTA_SCALE));
      // 已经贴边且继续往外滚：不拦截，交回默认行为（页面本身不滚动时也无副作用）
      if (!active && next === base) return;

      ev.preventDefault();
      runAnim(el, next, WHEEL_SMOOTH_TAU, axis);
    };

    // 外部滚动（定位按钮 / 键盘 / 原生拖拽滚动条等）时立即交还控制权
    const onScroll = () => {
      const a = animRef.current;
      if (!a || a.el !== el || a.rafId == null) return;
      if (Math.abs(scrollPos(el, axis) - a.current) > 2) stopAnim();
    };

    el.addEventListener("wheel", onWheel, { passive: false });
    el.addEventListener("scroll", onScroll, { passive: true });
    detachRef.current = () => {
      el.removeEventListener("wheel", onWheel);
      el.removeEventListener("scroll", onScroll);
    };
  });

  // 卸载时清理进行中的拖拽、滚动动画与全局状态
  useEffect(() => () => {
    cleanupRef.current?.();
    cleanupRef.current = null;
    detachRef.current?.();
    detachRef.current = null;
    attachedElRef.current = null;
    stopAnim();
    if (suppressTimerRef.current != null) {
      window.clearTimeout(suppressTimerRef.current);
      suppressTimerRef.current = null;
    }
    document.documentElement.classList.remove(ACTIVE_CLASS);
  }, [stopAnim]);

  const onPointerDown = useCallback(
    (e: ReactPointerEvent<T>) => {
      if (!enabled || e.button !== 0 || e.pointerType === "touch") return;
      const el = ref.current;
      if (!el) return;
      const target = e.target as HTMLElement | null;
      if (target?.closest("[data-drag-scroll-ignore]")) return;
      // 内容没有超出可视区（不可滚动）时不启动，避免白白吞掉点击
      if (scrollMax(el, axis) <= 1) return;

      // 先结束可能残留的上一轮拖拽（可能带惯性动画），再停掉滚轮/惯性缓动
      cleanupRef.current?.();
      cleanupRef.current = null;
      stopAnim();
      suppressClickRef.current = false;
      if (suppressTimerRef.current != null) {
        window.clearTimeout(suppressTimerRef.current);
        suppressTimerRef.current = null;
      }

      const pointerId = e.pointerId;
      const startPos = axisCoord(e, axis);
      const startScroll = scrollPos(el, axis);
      let dragging = false;
      let latestPos = startPos;
      // 速度采样（指针位置 + 时间），用于松手惯性
      const samples: { t: number; pos: number }[] = [{ t: performance.now(), pos: startPos }];

      // 按住期间禁止选中文本 / 原生拖拽图片，但不影响普通点击
      const preventNative = (ev: Event) => ev.preventDefault();

      const finish = () => {
        window.removeEventListener("pointermove", onMove);
        window.removeEventListener("pointerup", finish);
        window.removeEventListener("pointercancel", finish);
        window.removeEventListener("blur", finish);
        document.removeEventListener("selectstart", preventNative, true);
        document.removeEventListener("dragstart", preventNative, true);
        document.documentElement.classList.remove(ACTIVE_CLASS);
        draggingRef.current = false;
        cleanupRef.current = null;
        if (dragging) {
          const now = performance.now();
          const last = samples[samples.length - 1];
          let flingV = 0;
          // 松手前已停住（停顿超过 IDLE_GAP）则不触发惯性
          if (samples.length >= 2 && now - last.t <= VELOCITY_IDLE_GAP) {
            const first = samples[0];
            const dt = last.t - first.t;
            if (dt > 0) flingV = -(last.pos - first.pos) / dt; // px/ms，正值为向后滚动
          }
          if (Math.abs(flingV) > MIN_FLING_VELOCITY) {
            const v = Math.max(-MAX_FLING_VELOCITY, Math.min(MAX_FLING_VELOCITY, flingV));
            const max = scrollMax(el, axis);
            const flingTarget = Math.max(0, Math.min(max, scrollPos(el, axis) + v * FLING_TAU));
            // 把 tau 换成惯性时间常数：速度=(target-current)/tau 与松手速度无缝衔接
            runAnim(el, flingTarget, FLING_TAU, axis);
          }
          try {
            el.releasePointerCapture(pointerId);
          } catch {
            // 指针已失效时忽略
          }
          suppressClickRef.current = true;
          // click 在 pointerup 之后同步派发；留一点延迟兜底清除
          suppressTimerRef.current = window.setTimeout(() => {
            suppressClickRef.current = false;
            suppressTimerRef.current = null;
          }, 60);
        }
      };

      const onMove = (ev: PointerEvent) => {
        if (ev.pointerId !== pointerId) return;
        latestPos = axisCoord(ev, axis);
        const delta = latestPos - startPos;
        if (!dragging) {
          if (Math.abs(delta) < threshold) return;
          dragging = true;
          draggingRef.current = true;
          document.documentElement.classList.add(ACTIVE_CLASS);
          // 拖拽开始后再捕获指针：保证鼠标移出窗口也能收到 pointerup，且不影响普通点击的点击目标
          try {
            el.setPointerCapture(ev.pointerId);
          } catch {
            // 指针已失效时忽略
          }
        }
        ev.preventDefault();

        // 内容跟随指针（指数缓动抹平高回报率鼠标的抖动，松手后无缝接惯性）
        const max = scrollMax(el, axis);
        const desired = Math.max(0, Math.min(max, startScroll - delta));
        runAnim(el, desired, DRAG_FOLLOW_TAU, axis);

        const now = performance.now();
        samples.push({ t: now, pos: latestPos });
        // 保留窗口内样本，并留一个更早的基准点用于算速度
        while (samples.length > 2 && now - samples[0].t > VELOCITY_WINDOW) samples.shift();
      };

      window.addEventListener("pointermove", onMove, { passive: false });
      window.addEventListener("pointerup", finish);
      window.addEventListener("pointercancel", finish);
      window.addEventListener("blur", finish);
      document.addEventListener("selectstart", preventNative, true);
      document.addEventListener("dragstart", preventNative, true);
      cleanupRef.current = finish;
    },
    [enabled, ref, threshold, stopAnim, runAnim, axis],
  );

  const onClickCapture = useCallback((e: ReactMouseEvent<T>) => {
    if (!suppressClickRef.current) return;
    suppressClickRef.current = false;
    if (suppressTimerRef.current != null) {
      window.clearTimeout(suppressTimerRef.current);
      suppressTimerRef.current = null;
    }
    e.stopPropagation();
    e.preventDefault();
  }, []);

  return { onPointerDown, onClickCapture };
}
