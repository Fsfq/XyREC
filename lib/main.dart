import 'package:flutter/material.dart';
import 'ffi/recx_controller.dart';
import 'screens/library_screen.dart';
import 'screens/settings_screen.dart';
import 'screens/studio_screen.dart';
import 'theme/md3e_theme.dart';
import 'theme/md3e_tokens.dart';
import 'widgets/md3e_nav_rail.dart';
import 'widgets/mini_dock.dart';
import 'widgets/window_titlebar.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  runApp(const RecXApp());
}

class RecXApp extends StatefulWidget {
  const RecXApp({super.key});

  @override
  State<RecXApp> createState() => _RecXAppState();
}

class _RecXAppState extends State<RecXApp> {
  late final RecXController _controller;
  late final ThemeData _theme;

  @override
  void initState() {
    super.initState();
    _controller = RecXController();
    _theme = Md3eTheme.monochrome();
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return AnimatedBuilder(
      animation: _controller,
      builder: (context, _) {
        return Md3eMotionProvider(
          scheme: _controller.motionScheme,
          child: MaterialApp(
            title: 'XyREC',
            debugShowCheckedModeBanner: false,
            theme: _theme,
            home: _controller.miniMode
                ? MiniDock(controller: _controller)
                : _RecXShell(controller: _controller),
          ),
        );
      },
    );
  }
}

class _RecXShell extends StatefulWidget {
  const _RecXShell({required this.controller});
  final RecXController controller;

  @override
  State<_RecXShell> createState() => _RecXShellState();
}

class _RecXShellState extends State<_RecXShell> {
  int _selectedIndex = 0;
  bool _railExpanded = false;
  int _lastShownToast = 0;

  @override
  void initState() {
    super.initState();
    widget.controller.addListener(_onControllerUpdate);
  }

  @override
  void dispose() {
    widget.controller.removeListener(_onControllerUpdate);
    super.dispose();
  }

  void _onControllerUpdate() {
    final c = widget.controller;
    if (c.toastCounter != _lastShownToast &&
        c.toastMessage != null &&
        c.toastMessage!.isNotEmpty &&
        mounted) {
      _lastShownToast = c.toastCounter;
      final msg = c.toastMessage!;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (!mounted) return;
        ScaffoldMessenger.of(context)
          ..hideCurrentSnackBar()
          ..showSnackBar(
            SnackBar(
              content: Text(msg),
              duration: const Duration(seconds: 3),
              width: 380,
            ),
          );
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final ctrl = widget.controller;
    final tel = ctrl.telemetry;

    final destinations = [
      const NavRailDestination(
        label: 'Студия',
        icon: Icons.radio_button_checked_outlined,
        selectedIcon: Icons.radio_button_checked_rounded,
      ),
      NavRailDestination(
        label: 'Записи',
        icon: Icons.video_library_outlined,
        selectedIcon: Icons.video_library_rounded,
        badgeCount: ctrl.recordings.length,
      ),
      const NavRailDestination(
        label: 'Настройки',
        icon: Icons.tune_outlined,
        selectedIcon: Icons.tune_rounded,
      ),
    ];

    return Scaffold(
      backgroundColor: cs.surface,
      body: Column(
        children: [
          RecXWindowTitleBar(controller: ctrl),
          Divider(height: 1, color: cs.outlineVariant),
          Expanded(
            child: Row(
              children: [
                Md3eNavigationRail(
                  destinations: destinations,
                  selectedIndex: _selectedIndex,
                  expanded: _railExpanded,
                  isRecording: tel.isRecording,
                  isPaused: tel.isPaused,
                  onToggleExpand: () =>
                      setState(() => _railExpanded = !_railExpanded),
                  onSelect: (idx) {
                    setState(() => _selectedIndex = idx);
                    ctrl.setActiveTab(idx);
                  },
                  footer: const SizedBox.shrink(),
                ),
                VerticalDivider(width: 1, color: cs.outlineVariant),
                Expanded(
                  child: Container(
                    color: cs.surface,
                    child: AnimatedSwitcher(
                      duration: const Duration(milliseconds: 220),
                      switchInCurve: Curves.easeOutCubic,
                      switchOutCurve: Curves.easeInCubic,
                      transitionBuilder: (child, anim) {
                        return FadeTransition(opacity: anim, child: child);
                      },
                      child: KeyedSubtree(
                        key: ValueKey(_selectedIndex),
                        child: switch (_selectedIndex) {
                          0 => StudioScreen(controller: ctrl),
                          1 => LibraryScreen(controller: ctrl),
                          _ => SettingsScreen(controller: ctrl),
                        },
                      ),
                    ),
                  ),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}
