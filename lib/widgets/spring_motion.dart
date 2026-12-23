import 'package:flutter/material.dart';
import 'package:flutter/physics.dart';
import 'package:flutter/services.dart';
import '../theme/md3e_tokens.dart';

enum SpringRole {
  defaultSpatial,
  fastSpatial,
  slowSpatial,
  defaultEffects,
  fastEffects,
  slowEffects,
}

SpringDescription resolveSpring(BuildContext context, SpringRole role) {
  final scheme = Md3eMotionProvider.of(context);
  return switch (role) {
    SpringRole.defaultSpatial => Md3eMotion.defaultSpatial(scheme),
    SpringRole.fastSpatial => Md3eMotion.fastSpatial(scheme),
    SpringRole.slowSpatial => Md3eMotion.slowSpatial(scheme),
    SpringRole.defaultEffects => Md3eMotion.defaultEffects,
    SpringRole.fastEffects => Md3eMotion.fastEffects,
    SpringRole.slowEffects => Md3eMotion.slowEffects,
  };
}

class SpringValue extends StatefulWidget {
  const SpringValue({
    super.key,
    required this.target,
    required this.builder,
    this.role = SpringRole.defaultSpatial,
    this.child,
  });

  final double target;
  final SpringRole role;
  final Widget Function(BuildContext context, double value, Widget? child) builder;
  final Widget? child;

  @override
  State<SpringValue> createState() => _SpringValueState();
}

class _SpringValueState extends State<SpringValue>
    with SingleTickerProviderStateMixin {
  late final AnimationController _ctrl;
  double _lastTarget = 0;

  @override
  void initState() {
    super.initState();
    _lastTarget = widget.target;
    _ctrl = AnimationController.unbounded(vsync: this, value: widget.target);
  }

  @override
  void didUpdateWidget(SpringValue oldWidget) {
    super.didUpdateWidget(oldWidget);
    if ((widget.target - _lastTarget).abs() > 1e-5) {
      _lastTarget = widget.target;
      final spring = resolveSpring(context, widget.role);
      final sim = SpringSimulation(
        spring,
        _ctrl.value,
        widget.target,
        _ctrl.velocity,
      );
      _ctrl.animateWith(sim);
    }
  }

  @override
  void dispose() {
    _ctrl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AnimatedBuilder(
      animation: _ctrl,
      child: widget.child,
      builder: (context, child) => widget.builder(context, _ctrl.value, child),
    );
  }
}

class SpringColor extends StatefulWidget {
  const SpringColor({
    super.key,
    required this.color,
    required this.builder,
    this.role = SpringRole.defaultEffects,
    this.child,
  });

  final Color color;
  final SpringRole role;
  final Widget Function(BuildContext context, Color color, Widget? child) builder;
  final Widget? child;

  @override
  State<SpringColor> createState() => _SpringColorState();
}

class _SpringColorState extends State<SpringColor>
    with SingleTickerProviderStateMixin {
  late final AnimationController _ctrl;
  late Color _from;
  late Color _to;

  @override
  void initState() {
    super.initState();
    _from = widget.color;
    _to = widget.color;
    _ctrl = AnimationController.unbounded(vsync: this, value: 1.0);
  }

  @override
  void didUpdateWidget(SpringColor oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.color != _to) {
      final t = _ctrl.value.clamp(0.0, 1.0);
      _from = Color.lerp(_from, _to, t) ?? _to;
      _to = widget.color;
      final spring = resolveSpring(context, widget.role);
      _ctrl.value = 0.0;
      _ctrl.animateWith(SpringSimulation(spring, 0.0, 1.0, 0.0));
    }
  }

  @override
  void dispose() {
    _ctrl.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AnimatedBuilder(
      animation: _ctrl,
      child: widget.child,
      builder: (context, child) {
        final t = _ctrl.value.clamp(0.0, 1.0);
        final c = Color.lerp(_from, _to, t) ?? _to;
        return widget.builder(context, c, child);
      },
    );
  }
}

class ExpressivePressable extends StatefulWidget {
  const ExpressivePressable({
    super.key,
    required this.onTap,
    required this.builder,
    this.enabled = true,
    this.pressedScale = 0.96,
    this.hoverScale = 1.015,
    this.cursor = SystemMouseCursors.click,
    this.tooltip,
  });

  final VoidCallback? onTap;
  final bool enabled;
  final double pressedScale;
  final double hoverScale;
  final MouseCursor cursor;
  final String? tooltip;
  final Widget Function(
    BuildContext context,
    bool hovered,
    bool pressed,
  ) builder;

  @override
  State<ExpressivePressable> createState() => _ExpressivePressableState();
}

class _ExpressivePressableState extends State<ExpressivePressable> {
  bool _hovered = false;
  bool _pressed = false;
  bool _focused = false;

  @override
  Widget build(BuildContext context) {
    final active = widget.enabled && widget.onTap != null;
    final targetScale = !active
        ? 1.0
        : _pressed
            ? widget.pressedScale
            : _hovered
                ? widget.hoverScale
                : 1.0;

    Widget content = FocusableActionDetector(
      enabled: active,
      mouseCursor: active ? widget.cursor : SystemMouseCursors.forbidden,
      onShowFocusHighlight: (v) => setState(() => _focused = v),
      onShowHoverHighlight: (v) => setState(() {
        _hovered = v;
        if (!v) _pressed = false;
      }),
      shortcuts: const <ShortcutActivator, Intent>{
        SingleActivator(LogicalKeyboardKey.enter): ActivateIntent(),
        SingleActivator(LogicalKeyboardKey.space): ActivateIntent(),
      },
      actions: <Type, Action<Intent>>{
        ActivateIntent: CallbackAction<ActivateIntent>(
          onInvoke: (_) {
            if (active) widget.onTap?.call();
            return null;
          },
        ),
      },
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTapDown: active ? (_) => setState(() => _pressed = true) : null,
        onTapUp: active
            ? (_) {
                setState(() => _pressed = false);
                widget.onTap?.call();
              }
            : null,
        onTapCancel: active ? () => setState(() => _pressed = false) : null,
        child: Container(
          decoration: _focused
              ? BoxDecoration(
                  borderRadius: BorderRadius.circular(12),
                  border: Border.all(
                    color: Theme.of(context).colorScheme.primary,
                    width: 2,
                  ),
                )
              : null,
          child: SpringValue(
            target: targetScale,
            role: SpringRole.fastSpatial,
            builder: (ctx, scale, child) => Transform.scale(
              scale: scale,
              child: child,
            ),
            child: widget.builder(context, _hovered && active, _pressed && active),
          ),
        ),
      ),
    );

    if (widget.tooltip != null && widget.tooltip!.isNotEmpty) {
      content = Tooltip(message: widget.tooltip!, child: content);
    }
    return content;
  }
}
