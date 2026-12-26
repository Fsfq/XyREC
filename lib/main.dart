import 'package:flutter/material.dart';
import 'ffi/recx_controller.dart';
import 'screens/library_screen.dart';
import 'screens/settings_screen.dart';
import 'screens/studio_screen.dart';
import 'theme/md3e_theme.dart';
import 'theme/md3e_tokens.dart';
import 'widgets/md3e_nav_rail.dart';
import 'widgets/window_titlebar.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  PaintingBinding.instance.imageCache
    ..maximumSize = 8
    ..maximumSizeBytes = 2 * 1024 * 1024;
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
    return MaterialApp(
      title: 'XyREC',
      debugShowCheckedModeBanner: false,
      theme: _theme,
      home: ValueListenableBuilder<Md3eMotionScheme>(
        valueListenable: _controller.motionSchemeNotifier,
        child: _RecXShell(controller: _controller),
        builder: (context, scheme, child) {
          return Md3eMotionProvider(
            scheme: scheme,
            child: child!,
          );
        },
      ),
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
  bool _lastRecording = false;
  bool _lastPaused = false;
  int _lastRecordingsCount = 0;
  final List<bool> _tabVisited = [true, false, false];

  @override
  void initState() {
    super.initState();
    _lastRecording = widget.controller.telemetry.isRecording;
    _lastPaused = widget.controller.telemetry.isPaused;
    _lastRecordingsCount = widget.controller.recordings.length;
    widget.controller.addListener(_onControllerUpdate);
  }

  @override
  void dispose() {
    widget.controller.removeListener(_onControllerUpdate);
    super.dispose();
  }

  void _onControllerUpdate() {
    final c = widget.controller;
    final rec = c.telemetry.isRecording;
    final paused = c.telemetry.isPaused;
    final count = c.recordings.length;
    if (rec != _lastRecording ||
        paused != _lastPaused ||
        count != _lastRecordingsCount) {
      _lastRecording = rec;
      _lastPaused = paused;
      _lastRecordingsCount = count;
      if (mounted) setState(() {});
    }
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
              content: Text(
                msg,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: const TextStyle(fontSize: 12),
              ),
              behavior: SnackBarBehavior.floating,
              width: 340,
              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 9),
              duration: const Duration(seconds: 2),
              shape: RoundedRectangleBorder(
                borderRadius: BorderRadius.circular(Md3eRadius.full),
              ),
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
                    if (_selectedIndex == 1 && idx != 1) {
                      ctrl.playerStop();
                    }
                    setState(() {
                      _selectedIndex = idx;
                      _tabVisited[idx] = true;
                    });
                    ctrl.setActiveTab(idx);
                  },
                  footer: const SizedBox.shrink(),
                ),
                VerticalDivider(width: 1, color: cs.outlineVariant),
                Expanded(
                  child: Container(
                    color: cs.surface,
                    child: IndexedStack(
                      index: _selectedIndex,
                      children: [
                        TickerMode(
                          enabled: _selectedIndex == 0,
                          child: RepaintBoundary(
                            child: ListenableBuilder(
                              listenable: ctrl,
                              builder: (context, _) =>
                                  StudioScreen(controller: ctrl),
                            ),
                          ),
                        ),
                        TickerMode(
                          enabled: _selectedIndex == 1,
                          child: RepaintBoundary(
                            child: _tabVisited[1]
                                ? ListenableBuilder(
                                    listenable: ctrl,
                                    builder: (context, _) => LibraryScreen(
                                      controller: ctrl,
                                      isActive: _selectedIndex == 1,
                                    ),
                                  )
                                : const SizedBox.shrink(),
                          ),
                        ),
                        TickerMode(
                          enabled: _selectedIndex == 2,
                          child: RepaintBoundary(
                            child: _tabVisited[2]
                                ? ListenableBuilder(
                                    listenable: ctrl,
                                    builder: (context, _) =>
                                        SettingsScreen(controller: ctrl),
                                  )
                                : const SizedBox.shrink(),
                          ),
                        ),
                      ],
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
