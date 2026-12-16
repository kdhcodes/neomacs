//! Evaluator-published permission for predictable native pixel scrolling.
//! Read-only: keymap filters, autoloads and arbitrary Lisp are never executed
//! to speculate about an input. Unknown bindings retain ordinary delivery.

#[cfg(test)]
use crate::window::DisplayFrameManagerExt;
use neovm_eval::emacs_core::eval::Context;
use neovm_eval::emacs_core::eval::keymap_lookup::{
    command_remapping_lookup_in_keymaps, current_active_maps_for_position_read_only,
    list_keymap_lookup_one_unresolved, lookup_key_in_obarray,
};
use neovm_value::intern::{SymId, WellKnown};
use neovm_value::value::Value;

/// A fixed spelling consumed by the raw-input scroll predictor.
///
/// GNU reads these as DEFVAR/DEFUN statics (`Vpixel_scroll_precision_mode`,
/// `Qpre_command_hook`, ...). The predictor runs on every input event; each
/// entry is a DEFSYM table identity (a compile-time id, no lookup or lock),
/// no variable or function value is cached, and every read keeps its original
/// buffer/owner boundary.
struct ScrollSymbol {
    name: &'static str,
    symbol: WellKnown,
}

impl ScrollSymbol {
    const fn new(symbol: WellKnown) -> Self {
        Self {
            name: symbol.name(),
            symbol,
        }
    }

    #[inline]
    fn id(&self) -> SymId {
        self.symbol.id()
    }

    /// The symbol Value this probe used to construct, with the same
    /// constructor accounting.
    #[inline]
    fn value(&self) -> Value {
        Value::symbol(self.symbol)
    }
}

const NEOMACS_COMPOSITOR_SCROLLING: ScrollSymbol =
    ScrollSymbol::new(WellKnown::NeomacsCompositorScrolling);
const PIXEL_SCROLL_PRECISION_MODE: ScrollSymbol =
    ScrollSymbol::new(WellKnown::PixelScrollPrecisionMode);
const PRE_COMMAND_HOOK: ScrollSymbol = ScrollSymbol::new(WellKnown::PreCommandHook);
const ELDOC_LAST_MESSAGE: ScrollSymbol = ScrollSymbol::new(WellKnown::EldocLastMessage);
const MOUSE_WHEEL_CLICK_EVENT: ScrollSymbol = ScrollSymbol::new(WellKnown::MouseWheelClickEvent);
const NEOMACS_SCROLL_DEFINITION: ScrollSymbol =
    ScrollSymbol::new(WellKnown::NeomacsScrollDefinition);
const WINDOW_SCROLL_FUNCTIONS: ScrollSymbol = ScrollSymbol::new(WellKnown::WindowScrollFunctions);
const ISEARCH_MODE: ScrollSymbol = ScrollSymbol::new(WellKnown::IsearchMode);
const PREFIX_ARG: ScrollSymbol = ScrollSymbol::new(WellKnown::PrefixArg);
const CURRENT_PREFIX_ARG: ScrollSymbol = ScrollSymbol::new(WellKnown::CurrentPrefixArg);
const OVERRIDING_LOCAL_MAP: ScrollSymbol = ScrollSymbol::new(WellKnown::OverridingLocalMap);
const OVERRIDING_TERMINAL_LOCAL_MAP: ScrollSymbol =
    ScrollSymbol::new(WellKnown::OverridingTerminalLocalMap);
const PIXEL_SCROLL_PRECISION_LARGE_SCROLL_HEIGHT: ScrollSymbol =
    ScrollSymbol::new(WellKnown::PixelScrollPrecisionLargeScrollHeight);
const PIXEL_SCROLL_PRECISION_USE_MOMENTUM: ScrollSymbol =
    ScrollSymbol::new(WellKnown::PixelScrollPrecisionUseMomentum);
const PIXEL_SCROLL_PRECISION: ScrollSymbol = ScrollSymbol::new(WellKnown::PixelScrollPrecision);
const PIXEL_SCROLL_PRECISION_SCROLL_DOWN: ScrollSymbol =
    ScrollSymbol::new(WellKnown::PixelScrollPrecisionScrollDown);
const PIXEL_SCROLL_PRECISION_SCROLL_DOWN_PAGE: ScrollSymbol =
    ScrollSymbol::new(WellKnown::PixelScrollPrecisionScrollDownPage);
const PIXEL_SCROLL_PRECISION_SCROLL_UP: ScrollSymbol =
    ScrollSymbol::new(WellKnown::PixelScrollPrecisionScrollUp);
const PIXEL_SCROLL_PRECISION_SCROLL_UP_PAGE: ScrollSymbol =
    ScrollSymbol::new(WellKnown::PixelScrollPrecisionScrollUpPage);
const PIXEL_SCROLL_PRECISION_INTERPOLATE: ScrollSymbol =
    ScrollSymbol::new(WellKnown::PixelScrollPrecisionInterpolate);
const SET_WINDOW_START: ScrollSymbol = ScrollSymbol::new(WellKnown::SetWindowStart);
const SET_WINDOW_VSCROLL: ScrollSymbol = ScrollSymbol::new(WellKnown::SetWindowVscroll);
const WINDOW_TEXT_PIXEL_SIZE: ScrollSymbol = ScrollSymbol::new(WellKnown::WindowTextPixelSize);
const POSN_AT_X_Y: ScrollSymbol = ScrollSymbol::new(WellKnown::PosnAtXY);
const POSN_AT_POINT: ScrollSymbol = ScrollSymbol::new(WellKnown::PosnAtPoint);
const POS_VISIBLE_IN_WINDOW_P: ScrollSymbol = ScrollSymbol::new(WellKnown::PosVisibleInWindowP);
const VERTICAL_MOTION: ScrollSymbol = ScrollSymbol::new(WellKnown::VerticalMotion);
const KEY_TRANSLATION_MAP: ScrollSymbol = ScrollSymbol::new(WellKnown::KeyTranslationMap);
const INPUT_DECODE_MAP: ScrollSymbol = ScrollSymbol::new(WellKnown::InputDecodeMap);
const LOCAL_FUNCTION_KEY_MAP: ScrollSymbol = ScrollSymbol::new(WellKnown::LocalFunctionKeyMap);
const SPECIAL_EVENT_MAP: ScrollSymbol = ScrollSymbol::new(WellKnown::SpecialEventMap);
const WHEEL_UP: ScrollSymbol = ScrollSymbol::new(WellKnown::WheelUp);
const WHEEL_DOWN: ScrollSymbol = ScrollSymbol::new(WellKnown::WheelDown);

/// Stage-4 W5/E13 upper extension trait over the eval-owned type.
#[doc(hidden)]
pub trait ScrollContextExt {
    fn publish_committed_scroll_preview(
        &mut self,
        frame: crate::window::FrameId,
        window: crate::window::WindowId,
    );

    fn compositor_scrolling_enabled(&self, window: crate::window::WindowId) -> bool;

    fn permits_compositor_pixel_scroll(&self, window: crate::window::WindowId) -> bool;
}

fn scroll_bound_variable(
    ctx: &Context,
    window: crate::window::WindowId,
    variable: &ScrollSymbol,
) -> Option<Value> {
    let symbol_mode = ctx.symbol_mode();
    let frame = ctx.frame_manager().selected_frame()?;
    let buffer = frame
        .find_window(window)
        .and_then(|window| window.buffer_id())
        .and_then(|id| ctx.buffer_manager().get(id))?;
    let symbol = neovm_eval::emacs_core::builtins::symbols::resolve_variable_alias_id_in_obarray(
        ctx.obarray(),
        variable.value().as_symbol_id(symbol_mode)?,
    )
    .ok()?;
    let value = ctx
        .obarray()
        .read_localized_in_buffer(symbol, buffer)
        .or_else(|| buffer.buffer_local_value_id(symbol))
        .or_else(|| ctx.builtin_var_value(symbol))?;
    (!value.is_unbound()).then_some(value)
}

fn scroll_variable(
    ctx: &Context,
    window: crate::window::WindowId,
    variable: &ScrollSymbol,
) -> Option<Value> {
    let symbol_mode = ctx.symbol_mode();
    let frame = ctx.frame_manager().selected_frame()?;
    let buffer = frame
        .find_window(window)
        .and_then(|window| window.buffer_id())
        .and_then(|id| ctx.buffer_manager().get(id))?;
    let symbol = neovm_eval::emacs_core::builtins::symbols::resolve_variable_alias_id_in_obarray(
        ctx.obarray(),
        variable.value().as_symbol_id(symbol_mode)?,
    )
    .ok()?;
    let value = ctx
        .obarray()
        .read_localized_in_buffer(symbol, buffer)
        .or_else(|| buffer.buffer_local_value_id(symbol))
        .or_else(|| ctx.builtin_var_value(symbol))
        .unwrap_or(Value::NIL);
    (!value.is_unbound()).then_some(value)
}

/// Whether every function on `hook`, as the displayed buffer sees it, leaves a
/// predicted scroll valid. Bound the traversal to reject cycles.
fn hook_is_predictable(
    ctx: &Context,
    window: crate::window::WindowId,
    hook: &ScrollSymbol,
) -> bool {
    let mut functions = scroll_variable(ctx, window, hook);
    let mut global = false;
    for _ in 0..32 {
        let Some(tail) = functions else { return false };
        if tail.is_nil() {
            return true;
        }
        if !tail.is_cons() {
            return false;
        }
        let function = tail.cons_car();
        functions = Some(tail.cons_cdr());
        // A local hook's `t` includes the global hook.
        if function == Value::T && !global && tail.cons_cdr().is_nil() {
            global = true;
            let Some(symbol) = hook.value().as_symbol_id(ctx.symbol_mode()) else {
                return false;
            };
            functions = Some(ctx.variables().default_value(symbol).unwrap_or(Value::NIL));
            continue;
        }
        if !hook_function_is_predictable(ctx, window, function) {
            tracing::debug!(target: "neovm_core::scroll_prediction", hook = hook.name, ?function, "hook function requires evaluator dispatch");
            return false;
        }
    }
    false
}

/// Arbitrary Lisp may change what a scroll does, so an unknown function refuses
/// prediction. Two kinds are accepted: the standard functions below while they
/// still have their shipped definition, and any symbol whose owner declares
/// with a non-nil `neomacs-scroll-safe` property that it never scrolls, selects
/// another window, replaces the command or resizes the window.
fn hook_function_is_predictable(
    ctx: &Context,
    window: crate::window::WindowId,
    function: Value,
) -> bool {
    // Look properties up on the symbol itself: an uninterned hook function
    // must not borrow the declaration of its namesake.
    let (Some(symbol), Some(name)) = (
        function.as_symbol_id(ctx.symbol_mode()),
        function.as_symbol_name(ctx.symbol_mode()),
    ) else {
        return false;
    };
    if ctx
        .obarray()
        .get_property_id(symbol, neovm_value::intern::intern("neomacs-scroll-safe"))
        .is_some_and(|value| !value.is_nil())
    {
        return true;
    }
    let inert_now = match name {
        // Only a no-op while ElDoc shows nothing.
        "eldoc-pre-command-refresh-echo-area" => {
            scroll_variable(ctx, window, &ELDOC_LAST_MESSAGE).is_some_and(|value| value.is_nil())
        }
        "mwheel-filter-click-events" => {
            scroll_bound_variable(ctx, window, &MOUSE_WHEEL_CLICK_EVENT)
                .is_some_and(|value| value != WHEEL_UP.value() && value != WHEEL_DOWN.value())
        }
        "neomacs--release-startup-gc-ceiling" | "tooltip-hide" => true,
        _ => false,
    };
    inert_now
        && ctx
            .obarray()
            .symbol_function_id(symbol)
            .is_some_and(|definition| {
                !definition.is_nil()
                    && ctx
                        .obarray()
                        .get_property_id(symbol, NEOMACS_SCROLL_DEFINITION.id())
                        == Some(definition)
            })
}

impl ScrollContextExt for Context {
    fn publish_committed_scroll_preview(
        &mut self,
        frame: crate::window::FrameId,
        window: crate::window::WindowId,
    ) {
        if self.scroll_preview_fn.is_none() {
            return;
        }
        let inputs = self.input_progress.current_command_receipts();
        if inputs.is_empty() {
            return;
        }
        let Some(mut observer) = self.scroll_preview_fn.take() else {
            return;
        };
        observer(self, frame, window, inputs);
        self.scroll_preview_fn = Some(observer);
    }

    fn compositor_scrolling_enabled(&self, window: crate::window::WindowId) -> bool {
        scroll_variable(self, window, &NEOMACS_COMPOSITOR_SCROLLING)
            .is_some_and(|value| !value.is_nil())
    }

    fn permits_compositor_pixel_scroll(&self, window: crate::window::WindowId) -> bool {
        let symbol_mode = self.symbol_mode();
        // Raw input prediction relies on the selected window's keymaps and
        // command context. A resolved preview already has its destination
        // from canonical dispatch and only needs the target buffer's opt-in.
        if self
            .frame_manager()
            .selected_frame()
            .is_none_or(|frame| frame.selected_window != window)
        {
            return false;
        }
        // Timer redisplay may run with another current buffer. Policy belongs
        // to the displayed buffer and must not use that callback's locals.
        let variable = |symbol: &ScrollSymbol| scroll_variable(self, window, symbol);
        if variable(&NEOMACS_COMPOSITOR_SCROLLING).is_none_or(|value| value.is_nil())
            || variable(&PIXEL_SCROLL_PRECISION_MODE).is_none_or(|value| value.is_nil())
        {
            return false;
        }
        if !hook_is_predictable(self, window, &PRE_COMMAND_HOOK)
            || !hook_is_predictable(self, window, &WINDOW_SCROLL_FUNCTIONS)
        {
            return false;
        }
        for symbol in [
            &ISEARCH_MODE,
            &PREFIX_ARG,
            &CURRENT_PREFIX_ARG,
            &OVERRIDING_LOCAL_MAP,
            &OVERRIDING_TERMINAL_LOCAL_MAP,
            &PIXEL_SCROLL_PRECISION_LARGE_SCROLL_HEIGHT,
            &PIXEL_SCROLL_PRECISION_USE_MOMENTUM,
        ] {
            if variable(symbol).is_none_or(|value| !value.is_nil()) {
                tracing::debug!(target: "neovm_core::scroll_prediction", variable = symbol.name, value = ?variable(symbol), "prediction requires evaluator dispatch");
                return false;
            }
        }
        for symbol in [
            &PIXEL_SCROLL_PRECISION,
            &PIXEL_SCROLL_PRECISION_SCROLL_DOWN,
            &PIXEL_SCROLL_PRECISION_SCROLL_DOWN_PAGE,
            &PIXEL_SCROLL_PRECISION_SCROLL_UP,
            &PIXEL_SCROLL_PRECISION_SCROLL_UP_PAGE,
            &PIXEL_SCROLL_PRECISION_INTERPOLATE,
        ] {
            let Some(definition) = self.obarray().symbol_function_id(symbol.id()) else {
                return false;
            };
            if definition.is_nil()
                || self
                    .obarray()
                    .get_property_id(symbol.id(), NEOMACS_SCROLL_DEFINITION.id())
                    != Some(definition)
            {
                tracing::debug!(target: "neovm_core::scroll_prediction", function = symbol.name, "scroll definition changed or is unverified");
                return false;
            }
        }
        for symbol in [
            &SET_WINDOW_START,
            &SET_WINDOW_VSCROLL,
            &WINDOW_TEXT_PIXEL_SIZE,
            &POSN_AT_X_Y,
            &POSN_AT_POINT,
            &POS_VISIBLE_IN_WINDOW_P,
            &VERTICAL_MOTION,
        ] {
            if self
                .obarray()
                .symbol_function_id(symbol.id())
                .and_then(|value| value.as_subr_id())
                != symbol.value().as_symbol_id(symbol_mode)
            {
                tracing::debug!(target: "neovm_core::scroll_prediction", function = symbol.name, "scroll primitive is customized");
                return false;
            }
        }
        let Ok(maps) = current_active_maps_for_position_read_only(
            self,
            true,
            Some(&Value::make_window(window.0)),
        ) else {
            return false;
        };
        let command = PIXEL_SCROLL_PRECISION.value();
        if command_remapping_lookup_in_keymaps(
            &maps,
            command.as_symbol_id(symbol_mode).unwrap(),
            symbol_mode,
        )
        .is_some()
        {
            return false;
        }
        [&WHEEL_UP, &WHEEL_DOWN].iter().all(|symbol| {
            let event = symbol.value();
            for map_symbol in [
                &KEY_TRANSLATION_MAP,
                &INPUT_DECODE_MAP,
                &LOCAL_FUNCTION_KEY_MAP,
                &SPECIAL_EVENT_MAP,
            ] {
                let Some(map) = variable(map_symbol) else {
                    return false;
                };
                if !map.is_nil()
                    && !list_keymap_lookup_one_unresolved(&map, &event, symbol_mode).is_nil()
                {
                    return false;
                }
            }
            maps.iter()
                .find_map(|map| {
                    let binding =
                        lookup_key_in_obarray(self.obarray(), map, &[event], true, symbol_mode);
                    (!binding.is_nil()).then(|| {
                        binding == command
                            && list_keymap_lookup_one_unresolved(map, &event, symbol_mode)
                                == command
                    })
                })
                .unwrap_or(false)
        })
    }
}

// The default bodies above are the implementation; this binds them to the
// upper-layer type that owns the state.

#[cfg(test)]
#[path = "tests/scroll_test.rs"]
mod tests;
