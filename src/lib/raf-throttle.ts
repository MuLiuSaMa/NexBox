/**
 * 把高频事件回调合并到每帧一次：同一帧内的多次调用只保留最后一次参数。
 *
 * mousemove / pointermove 在高回报率鼠标下单帧可触发多次，每次都 setState 会让
 * React 在一帧内重复渲染。这里把回调排进 rAF，样式/状态写入按帧合并。
 *
 * 注意：拖拽几何类（位置/尺寸）若要求松手瞬间的最终值精确，应在 mouseup 时
 * 自行补一次同步计算，不要只依赖本工具的最后一帧。
 */
export function rafThrottle<Args extends unknown[]>(fn: (...args: Args) => void) {
  let frame = 0;
  let lastArgs: Args | null = null;

  const run = () => {
    frame = 0;
    const args = lastArgs;
    lastArgs = null;
    if (args) fn(...args);
  };

  const throttled = (...args: Args) => {
    lastArgs = args;
    if (frame === 0) frame = requestAnimationFrame(run);
  };

  throttled.cancel = () => {
    if (frame !== 0) cancelAnimationFrame(frame);
    frame = 0;
    lastArgs = null;
  };

  return throttled;
}
