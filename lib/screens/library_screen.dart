import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import '../ffi/recx_controller.dart';
import '../theme/md3e_tokens.dart';
import '../widgets/md3e_button_group.dart';
import '../widgets/spring_motion.dart';

enum _LibraryFilter { all, video, audio, image }

enum _LibrarySort { newest, oldest, size, duration }

String _sortLabel(_LibrarySort sort) => switch (sort) {
      _LibrarySort.newest => 'Новые',
      _LibrarySort.oldest => 'Старые',
      _LibrarySort.size => 'Размер',
      _LibrarySort.duration => 'Длительность',
    };

String _formatSpeed(double speed) {
  if ((speed - 0.5).abs() < 0.05) return '0.5×';
  if ((speed - 1.5).abs() < 0.05) return '1.5×';
  if ((speed - 2.0).abs() < 0.05) return '2×';
  return '1×';
}

const List<double> _speedSteps = [0.5, 1.0, 1.5, 2.0];

class LibraryScreen extends StatefulWidget {
  const LibraryScreen({
    super.key,
    required this.controller,
    this.isActive = true,
  });
  final RecXController controller;
  final bool isActive;

  @override
  State<LibraryScreen> createState() => _LibraryScreenState();
}

class _LibraryScreenState extends State<LibraryScreen> {
  _LibraryFilter _filter = _LibraryFilter.all;
  _LibrarySort _sort = _LibrarySort.newest;
  final TextEditingController _searchCtrl = TextEditingController();
  final FocusNode _searchFocusNode = FocusNode();
  final FocusNode _inlinePlayerFocusNode = FocusNode();
  String _searchQuery = '';
  String? _selectedPath;
  final Map<String, ({String path, bool exists})> _thumbCache = {};
  bool _playerActive = false;
  bool _playerPaused = false;
  bool _playerMuted = false;
  double _playerSpeed = 1.0;
  int _playerPosMs = 0;
  int _playerDurMs = 0;
  bool _scrubbing = false;
  int _scrubMs = 0;
  int? _trimInMs;
  int? _trimOutMs;
  bool _fullscreen = false;
  bool _loopEnabled = false;
  bool _playerSawActive = false;
  DateTime? _playerOpeningUntil;
  OverlayEntry? _fullscreenEntry;
  final ValueNotifier<int> _overlayRev = ValueNotifier<int>(0);
  String? _playingPath;
  Timer? _playerTimer;

  void _removeFullscreenOverlay() {
    _fullscreenEntry?.remove();
    _fullscreenEntry = null;
  }

  void _syncFullscreenOverlay() {
    final shouldShow = _fullscreen && _playerActive && _playingPath != null;
    if (!shouldShow) {
      _removeFullscreenOverlay();
      return;
    }
    if (_fullscreenEntry != null) {
      _overlayRev.value++;
      return;
    }
    final overlay = Overlay.of(context, rootOverlay: true);
    final entry = OverlayEntry(
      builder: (_) => ValueListenableBuilder<int>(
        valueListenable: _overlayRev,
        builder: (ctx, _, _) {
          final playingEntry = widget.controller.recordings
              .where((r) => r.path == _playingPath)
              .firstOrNull;
          if (!_fullscreen || !_playerActive || playingEntry == null) {
            return const SizedBox.shrink();
          }
          final displayPosMs = _scrubbing ? _scrubMs : _playerPosMs;
          final playingDurMs =
              _playerDurMs > 0 ? _playerDurMs : playingEntry.durationMs;
          return _FullscreenPlayerOverlay(
            entry: playingEntry,
            textureId: widget.controller.previewTextureId,
            paused: _playerPaused,
            muted: _playerMuted,
            speed: _playerSpeed,
            scrubbing: _scrubbing,
            positionMs: displayPosMs,
            durationMs: playingDurMs,
            trimInMs: _trimInMs,
            trimOutMs: _trimOutMs,
            onTogglePause: () {
              final p = widget.controller.playerTogglePause();
              setState(() => _playerPaused = p);
              _overlayRev.value++;
            },
            onSeekRelative: (delta) {
              _seekRelative(delta);
              _overlayRev.value++;
            },
            onToggleMute: () {
              _toggleMute();
              _overlayRev.value++;
            },
            onCycleSpeed: () {
              _cycleSpeed();
              _overlayRev.value++;
            },
            onSelectSpeed: (s) {
              _setSpeed(s);
              _overlayRev.value++;
            },
            onMarkIn: () {
              _markTrimIn();
              _overlayRev.value++;
            },
            onMarkOut: () {
              _markTrimOut();
              _overlayRev.value++;
            },
            onClearTrim: () {
              _clearTrimMarks();
              _overlayRev.value++;
            },
            onSaveTrim: () =>
                _saveTrimFromOverlay(playingEntry, playingDurMs),
            onSnapshot: widget.controller.playerSnapshotPng,
            onStepFrame: widget.controller.playerStepFrame,
            onCopyFile: () =>
                widget.controller.copyFileToClipboard(playingEntry.path),
            loopEnabled: _loopEnabled,
            onToggleLoop: () {
              setState(() => _loopEnabled = !_loopEnabled);
              _overlayRev.value++;
            },
            onSeekStart: (ms) {
              _onSeekStart(ms);
              _overlayRev.value++;
            },
            onSeekChanged: (ms) {
              _onSeekChanged(ms);
              _overlayRev.value++;
            },
            onSeekEnd: (ms) {
              _onSeekEnd(ms);
              _overlayRev.value++;
            },
            onToggleFullscreen: _toggleFullscreen,
            onOpenExternal: () =>
                widget.controller.openFile(playingEntry.path),
            onExitFullscreen: _exitFullscreen,
          );
        },
      ),
    );
    _fullscreenEntry = entry;
    overlay.insert(entry);
  }

  @override
  void initState() {
    super.initState();
    _searchCtrl.addListener(_onSearchChanged);
  }

  void _onSearchChanged() {
    final q = _searchCtrl.text.trim();
    if (q != _searchQuery) {
      setState(() => _searchQuery = q);
    }
  }

  @override
  void didUpdateWidget(covariant LibraryScreen oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.isActive && !widget.isActive && _playerActive) {
      _playerTimer?.cancel();
      widget.controller.playerStop();
      _playerActive = false;
      _playerPaused = false;
      _playerMuted = false;
      _playerSpeed = 1.0;
      _playingPath = null;
      _playerPosMs = 0;
      _scrubbing = false;
      _scrubMs = 0;
      _trimInMs = null;
      _trimOutMs = null;
      _loopEnabled = false;
      _fullscreen = false;
      _removeFullscreenOverlay();
    }
  }

  @override
  void dispose() {
    _removeFullscreenOverlay();
    _overlayRev.dispose();
    _searchCtrl.removeListener(_onSearchChanged);
    _searchCtrl.dispose();
    _searchFocusNode.dispose();
    _inlinePlayerFocusNode.dispose();
    _playerTimer?.cancel();
    if (_playerActive) {
      widget.controller.playerStop();
    }
    super.dispose();
  }

  void _startInlinePlayer(RecordingEntry entry, {bool fullscreen = false}) {
    if (!entry.isVideo) {
      widget.controller.openFile(entry.path);
      return;
    }
    if (widget.controller.playerOpen(entry.path)) {
      setState(() {
        _playerActive = true;
        _playerPaused = false;
        _playerMuted = false;
        _playerSpeed = 1.0;
        _playingPath = entry.path;
        _playerPosMs = 0;
        _playerDurMs = entry.durationMs;
        _scrubbing = false;
        _scrubMs = 0;
        _trimInMs = null;
        _trimOutMs = null;
        _loopEnabled = false;
        _playerSawActive = false;
        _playerOpeningUntil = DateTime.now().add(const Duration(seconds: 3));
        _fullscreen = fullscreen;
      });
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _syncFullscreenOverlay();
      });
      _playerTimer?.cancel();
      _playerTimer = Timer.periodic(const Duration(milliseconds: 200), (_) {
        if (!mounted) return;
        final st = widget.controller.playerState();
        final active = st['active'] == true;
        if (active) _playerSawActive = true;
        final stillOpening = !_playerSawActive &&
            _playerOpeningUntil != null &&
            DateTime.now().isBefore(_playerOpeningUntil!);
        final reallyStopped = !active && !stillOpening;
        setState(() {
          if (active || reallyStopped) {
            _playerActive = active;
          }
          _playerPaused = st['paused'] == true;
          if (st.containsKey('muted')) {
            _playerMuted = st['muted'] == true;
          }
          final sp = (st['speed'] as num?)?.toDouble();
          if (sp != null && sp > 0) {
            _playerSpeed = sp;
          }
          if (!_scrubbing) {
            _playerPosMs = (st['pos_ms'] as num?)?.toInt() ?? _playerPosMs;
          }
          final d = (st['dur_ms'] as num?)?.toInt() ?? 0;
          if (d > 0) _playerDurMs = d;
          if (_loopEnabled && active && !_playerPaused && !_scrubbing) {
            final loopIn = _trimInMs ?? 0;
            final loopOut = _trimOutMs ?? _playerDurMs;
            if (loopOut - loopIn >= 300 && _playerPosMs >= loopOut) {
              widget.controller.playerSeek(loopIn);
              _playerPosMs = loopIn;
            }
          }
          if (reallyStopped) {
            _fullscreen = false;
            _loopEnabled = false;
            _trimInMs = null;
            _trimOutMs = null;
          }
        });
        _syncFullscreenOverlay();
        if (reallyStopped) {
          _playerTimer?.cancel();
        }
      });
    }
  }

  void _stopInlinePlayer() {
    _playerTimer?.cancel();
    _removeFullscreenOverlay();
    widget.controller.playerStop();
    setState(() {
      _playerActive = false;
      _playerPaused = false;
      _playerMuted = false;
      _playerSpeed = 1.0;
      _playingPath = null;
      _playerPosMs = 0;
      _scrubbing = false;
      _scrubMs = 0;
      _trimInMs = null;
      _trimOutMs = null;
      _loopEnabled = false;
      _playerSawActive = false;
      _playerOpeningUntil = null;
      _fullscreen = false;
    });
  }

  void _toggleMute() {
    if (!_playerActive) return;
    final next = widget.controller.playerSetMuted(!_playerMuted);
    setState(() => _playerMuted = next);
  }

  void _cycleSpeed() {
    if (!_playerActive) return;
    int idx = _speedSteps.indexWhere((s) => (s - _playerSpeed).abs() < 0.05);
    if (idx < 0) idx = 1;
    final next = _speedSteps[(idx + 1) % _speedSteps.length];
    final applied = widget.controller.playerSetSpeed(next);
    setState(() => _playerSpeed = applied > 0 ? applied : next);
  }

  void _setSpeed(double speed) {
    if (!_playerActive) return;
    final applied = widget.controller.playerSetSpeed(speed);
    setState(() => _playerSpeed = applied > 0 ? applied : speed);
  }

  void _seekRelative(int deltaMs) {
    if (!_playerActive) return;
    final current = _scrubbing ? _scrubMs : _playerPosMs;
    final maxDur = _playerDurMs > 0 ? _playerDurMs : current + deltaMs;
    final target = (current + deltaMs).clamp(0, maxDur > 0 ? maxDur : 0);
    widget.controller.playerSeek(target);
    setState(() {
      _scrubbing = false;
      _scrubMs = target;
      _playerPosMs = target;
    });
  }

  void _markTrimIn() {
    final pos = _scrubbing ? _scrubMs : _playerPosMs;
    setState(() {
      _trimInMs = pos;
      if (_trimOutMs != null && _trimOutMs! <= pos) {
        _trimOutMs = null;
      }
    });
  }

  void _markTrimOut() {
    final pos = _scrubbing ? _scrubMs : _playerPosMs;
    setState(() {
      _trimOutMs = pos;
      if (_trimInMs != null && _trimInMs! >= pos) {
        _trimInMs = null;
      }
    });
  }

  void _clearTrimMarks() {
    setState(() {
      _trimInMs = null;
      _trimOutMs = null;
    });
  }

  void _saveTrimFromOverlay(RecordingEntry entry, int totalDurMs) {
    final start = _trimInMs ?? 0;
    final end = _trimOutMs ?? totalDurMs;
    if (end - start < 500) return;
    widget.controller.trimRecording(entry, start, end);
    setState(() {
      _trimInMs = null;
      _trimOutMs = null;
    });
  }

  void _onSeekStart(int ms) {
    setState(() {
      _scrubbing = true;
      _scrubMs = ms;
    });
  }

  void _onSeekChanged(int ms) {
    setState(() {
      _scrubbing = true;
      _scrubMs = ms;
    });
  }

  void _onSeekEnd(int ms) {
    widget.controller.playerSeek(ms);
    setState(() {
      _scrubbing = false;
      _scrubMs = ms;
      _playerPosMs = ms;
    });
  }

  void _toggleFullscreen() {
    if (!_playerActive) return;
    setState(() => _fullscreen = !_fullscreen);
    _syncFullscreenOverlay();
    if (!_fullscreen) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted && _playerActive && !_searchFocusNode.hasFocus) {
          _inlinePlayerFocusNode.requestFocus();
        }
      });
    }
  }

  void _exitFullscreen() {
    if (!_fullscreen && !_playerActive) return;
    _stopInlinePlayer();
  }

  KeyEventResult _handleInlineKey(FocusNode node, KeyEvent event) {
    if (event is! KeyDownEvent) return KeyEventResult.ignored;
    if (!_playerActive || _fullscreen || _searchFocusNode.hasFocus) {
      return KeyEventResult.ignored;
    }
    final key = event.logicalKey;
    if (key == LogicalKeyboardKey.space) {
      final p = widget.controller.playerTogglePause();
      setState(() => _playerPaused = p);
      return KeyEventResult.handled;
    }
    if (key == LogicalKeyboardKey.arrowLeft) {
      _seekRelative(-5000);
      return KeyEventResult.handled;
    }
    if (key == LogicalKeyboardKey.arrowRight) {
      _seekRelative(5000);
      return KeyEventResult.handled;
    }
    if (key == LogicalKeyboardKey.keyM) {
      _toggleMute();
      return KeyEventResult.handled;
    }
    if (key == LogicalKeyboardKey.keyF) {
      _toggleFullscreen();
      return KeyEventResult.handled;
    }
    if (key == LogicalKeyboardKey.escape) {
      _stopInlinePlayer();
      return KeyEventResult.handled;
    }
    return KeyEventResult.ignored;
  }

  String? _thumbFor(RecordingEntry entry) {
    if (!entry.isVideo && !entry.isImage) return null;
    final cached = _thumbCache[entry.path];
    if (cached != null) return cached.exists ? cached.path : null;
    final result = widget.controller.getThumbnailPath(entry.path);
    final exists = result.isNotEmpty && File(result).existsSync();
    _thumbCache[entry.path] = (path: result, exists: exists);
    return exists ? result : null;
  }

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final all = widget.controller.recordings;
    final queryLower = _searchQuery.toLowerCase();
    final filtered = all.where((e) {
      final matchesFilter = switch (_filter) {
        _LibraryFilter.all => true,
        _LibraryFilter.video => e.isVideo,
        _LibraryFilter.audio => e.isAudio,
        _LibraryFilter.image => e.isImage,
      };
      if (!matchesFilter) return false;
      if (queryLower.isEmpty) return true;
      return e.filename.toLowerCase().contains(queryLower);
    }).toList();

    filtered.sort((a, b) => switch (_sort) {
          _LibrarySort.newest => b.modifiedEpochMs.compareTo(a.modifiedEpochMs),
          _LibrarySort.oldest => a.modifiedEpochMs.compareTo(b.modifiedEpochMs),
          _LibrarySort.size => b.sizeBytes.compareTo(a.sizeBytes),
          _LibrarySort.duration => b.durationMs.compareTo(a.durationMs),
        });

    RecordingEntry? selected;
    if (filtered.isNotEmpty) {
      selected = filtered.firstWhere(
        (e) => e.path == _selectedPath,
        orElse: () => filtered.first,
      );
      _selectedPath = selected.path;
    }

    RecordingEntry? playingEntry;
    if (_playingPath != null) {
      for (final e in all) {
        if (e.path == _playingPath) {
          playingEntry = e;
          break;
        }
      }
    }
    final displayPosMs = _scrubbing ? _scrubMs : _playerPosMs;
    final showFullscreen = _fullscreen &&
        _playerActive &&
        playingEntry != null &&
        widget.controller.previewTextureId >= 0;

    return Focus(
      focusNode: _inlinePlayerFocusNode,
      onKeyEvent: _handleInlineKey,
      child: Stack(
        fit: StackFit.expand,
        children: [
          ExcludeFocus(
            excluding: showFullscreen,
            child: Padding(
              padding: const EdgeInsets.fromLTRB(24, 16, 24, 20),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Row(
                  children: [
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(
                            'Библиотека записей',
                            style:
                                Md3eTypography.emphasizedHeadlineSmall(context),
                          ),
                          const SizedBox(height: 2),
                          Text(
                            widget.controller.config.outputDir.isEmpty
                                ? 'Папка по умолчанию'
                                : widget.controller.config.outputDir,
                            overflow: TextOverflow.ellipsis,
                            maxLines: 1,
                            style: Theme.of(context)
                                .textTheme
                                .bodySmall
                                ?.copyWith(color: cs.onSurfaceVariant),
                          ),
                        ],
                      ),
                    ),
                    const SizedBox(width: 12),
                    FilledButton.tonalIcon(
                      onPressed: widget.controller.openOutputFolder,
                      style: FilledButton.styleFrom(
                        minimumSize: const Size(0, 40),
                        fixedSize: const Size.fromHeight(40),
                        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                        visualDensity: VisualDensity.standard,
                        shape: const RoundedRectangleBorder(
                          borderRadius: BorderRadius.horizontal(
                            left: Radius.circular(Md3eRadius.full),
                            right: Radius.circular(6),
                          ),
                        ),
                      ),
                      icon: const Icon(Icons.folder_open_rounded, size: 18),
                      label: const Text('Папка'),
                    ),
                    const SizedBox(width: 2),
                    IconButton.filledTonal(
                      onPressed: () {
                        _thumbCache.clear();
                        widget.controller.refreshRecordings();
                      },
                      style: IconButton.styleFrom(
                        minimumSize: const Size(44, 40),
                        fixedSize: const Size(44, 40),
                        padding: EdgeInsets.zero,
                        tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                        visualDensity: VisualDensity.standard,
                        shape: const RoundedRectangleBorder(
                          borderRadius: BorderRadius.horizontal(
                            left: Radius.circular(6),
                            right: Radius.circular(Md3eRadius.full),
                          ),
                        ),
                      ),
                      tooltip: 'Обновить',
                      icon: const Icon(Icons.refresh_rounded, size: 20),
                    ),
                  ],
                ),
                const SizedBox(height: 12),
                Row(
                  children: [
                    ConstrainedBox(
                      constraints: const BoxConstraints(maxWidth: 360),
                      child: Md3eConnectedButtonGroup<_LibraryFilter>(
                        height: 36,
                        selected: _filter,
                        onSelected: (f) => setState(() => _filter = f),
                        options: const [
                          ConnectedGroupOption(
                              value: _LibraryFilter.all, label: 'Все'),
                          ConnectedGroupOption(
                              value: _LibraryFilter.video, label: 'Видео'),
                          ConnectedGroupOption(
                              value: _LibraryFilter.audio, label: 'Аудио'),
                          ConnectedGroupOption(
                              value: _LibraryFilter.image, label: 'Скриншоты'),
                        ],
                      ),
                    ),
                    const SizedBox(width: 10),
                    Expanded(
                      child: Container(
                        height: 36,
                        alignment: Alignment.center,
                        decoration: BoxDecoration(
                          color: cs.surfaceContainerLow,
                          borderRadius: const BorderRadius.horizontal(
                            left: Radius.circular(Md3eRadius.full),
                            right: Radius.circular(6),
                          ),
                        ),
                        child: TextField(
                          controller: _searchCtrl,
                          focusNode: _searchFocusNode,
                          style: Theme.of(context).textTheme.bodyMedium,
                          textAlignVertical: TextAlignVertical.center,
                          decoration: InputDecoration(
                            hintText: 'Поиск по имени...',
                            hintStyle: Theme.of(context)
                                .textTheme
                                .bodySmall
                                ?.copyWith(color: cs.onSurfaceVariant),
                            filled: false,
                            isCollapsed: true,
                            contentPadding:
                                const EdgeInsets.symmetric(horizontal: 12),
                            border: InputBorder.none,
                            enabledBorder: InputBorder.none,
                            focusedBorder: InputBorder.none,
                            prefixIcon: Icon(
                              Icons.search_rounded,
                              size: 18,
                              color: cs.onSurfaceVariant,
                            ),
                            prefixIconConstraints:
                                const BoxConstraints(minWidth: 36),
                            suffixIcon: _searchQuery.isNotEmpty
                                ? IconButton(
                                    onPressed: () {
                                      _searchCtrl.clear();
                                      _searchFocusNode.unfocus();
                                    },
                                    padding: EdgeInsets.zero,
                                    constraints: const BoxConstraints(
                                        minWidth: 32, minHeight: 32),
                                    tooltip: 'Очистить',
                                    icon: Icon(
                                      Icons.close_rounded,
                                      size: 16,
                                      color: cs.onSurfaceVariant,
                                    ),
                                  )
                                : null,
                          ),
                        ),
                      ),
                    ),
                    const SizedBox(width: 2),
                    PopupMenuButton<_LibrarySort>(
                      initialValue: _sort,
                      tooltip: 'Сортировка',
                      onSelected: (s) => setState(() => _sort = s),
                      position: PopupMenuPosition.under,
                      itemBuilder: (ctx) => [
                        for (final s in _LibrarySort.values)
                          PopupMenuItem<_LibrarySort>(
                            value: s,
                            child: Row(
                              children: [
                                Icon(
                                  s == _sort
                                      ? Icons.check_rounded
                                      : Icons.sort_rounded,
                                  size: 16,
                                  color: s == _sort
                                      ? cs.primary
                                      : Colors.transparent,
                                ),
                                const SizedBox(width: 8),
                                Text(_sortLabel(s)),
                              ],
                            ),
                          ),
                      ],
                      child: Container(
                        height: 36,
                        padding: const EdgeInsets.symmetric(horizontal: 12),
                        decoration: BoxDecoration(
                          color: cs.surfaceContainerLow,
                          borderRadius: const BorderRadius.horizontal(
                            left: Radius.circular(6),
                            right: Radius.circular(Md3eRadius.full),
                          ),
                        ),
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Icon(
                              Icons.sort_rounded,
                              size: 16,
                              color: cs.onSurfaceVariant,
                            ),
                            const SizedBox(width: 6),
                            Text(
                              _sortLabel(_sort),
                              style: Theme.of(context)
                                  .textTheme
                                  .labelMedium
                                  ?.copyWith(color: cs.onSurface),
                            ),
                            const SizedBox(width: 2),
                            Icon(
                              Icons.arrow_drop_down_rounded,
                              size: 18,
                              color: cs.onSurfaceVariant,
                            ),
                          ],
                        ),
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 12),
                Expanded(
                  child: filtered.isEmpty
                      ? _EmptyLibrary(
                          isAll: _filter == _LibraryFilter.all &&
                              _searchQuery.isEmpty,
                          hasSearch: _searchQuery.isNotEmpty,
                        )
                      : Row(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          children: [
                            Expanded(
                              flex: 5,
                              child: ListView.separated(
                                itemCount: filtered.length,
                                separatorBuilder: (_, _) =>
                                    const SizedBox(height: 2),
                                itemBuilder: (ctx, i) {
                                  final item = filtered[i];
                                  final isSel = selected?.path == item.path;
                                  return _RecordingTile(
                                    entry: item,
                                    selected: isSel,
                                    isFirst: i == 0,
                                    isLast: i == filtered.length - 1,
                                    thumbPath: _thumbFor(item),
                                    onSelect: () {
                                      setState(() => _selectedPath = item.path);
                                      if (_playerActive &&
                                          !_searchFocusNode.hasFocus) {
                                        _inlinePlayerFocusNode.requestFocus();
                                      }
                                    },
                                    onDoubleTap: () {
                                      setState(() => _selectedPath = item.path);
                                      _startInlinePlayer(item,
                                          fullscreen: true);
                                    },
                                    onPlay: () =>
                                        widget.controller.openFile(item.path),
                                  );
                                },
                              ),
                            ),
                            if (selected != null) ...[
                              const SizedBox(width: 16),
                              SizedBox(
                                width: 340,
                                child: _PreviewInspector(
                                  entry: selected,
                                  thumbPath: _thumbFor(selected),
                                  textureId: widget.controller.previewTextureId,
                                  isPlayingInline: _playerActive &&
                                      _playingPath == selected.path,
                                  playerPaused: _playerPaused,
                                  playerMuted: _playerMuted,
                                  playerSpeed: _playerSpeed,
                                  isFullscreen: _fullscreen,
                                  playerPosMs: _playerActive &&
                                          _playingPath == selected.path
                                      ? displayPosMs
                                      : 0,
                                  playerDurMs: _playerDurMs > 0 &&
                                          _playingPath == selected.path
                                      ? _playerDurMs
                                      : selected.durationMs,
                                  onPlayInline: () => _startInlinePlayer(
                                      selected!,
                                      fullscreen: false),
                                  onPlayFullscreen: () => _startInlinePlayer(
                                      selected!,
                                      fullscreen: true),
                                  onTogglePause: () {
                                    final p =
                                        widget.controller.playerTogglePause();
                                    setState(() => _playerPaused = p);
                                  },
                                  onToggleMute: _toggleMute,
                                  onCycleSpeed: _cycleSpeed,
                                  onSelectSpeed: _setSpeed,
                                  onSeekStart: _onSeekStart,
                                  onSeekChanged: _onSeekChanged,
                                  onSeekEnd: _onSeekEnd,
                                  onToggleFullscreen: _toggleFullscreen,
                                  onStopInline: _stopInlinePlayer,
                                  onOpenExternal: () => widget.controller
                                      .openFile(selected!.path),
                                  onTrim: selected.isVideo &&
                                          selected.durationMs > 1000
                                      ? () =>
                                          _showTrimDialog(context, selected!)
                                      : null,
                                  onRename: () =>
                                      _showRenameDialog(context, selected!),
                                  onReveal: () => widget.controller
                                      .revealInExplorer(selected!.path),
                                  onDelete: () =>
                                      _confirmDelete(context, selected!),
                                ),
                              ),
                            ],
                          ],
                        ),
                ),
              ],
            ),
          ),
          ),
        ],
      ),
    );
  }

  Future<void> _showRenameDialog(
      BuildContext context, RecordingEntry entry) async {
    final ext = entry.extension.isNotEmpty ? '.${entry.extension}' : '';
    final baseName = ext.isNotEmpty && entry.filename.toLowerCase().endsWith(ext.toLowerCase())
        ? entry.filename.substring(0, entry.filename.length - ext.length)
        : entry.filename;
    final ctrl = TextEditingController(text: baseName);
    ctrl.selection = TextSelection(baseOffset: 0, extentOffset: baseName.length);
    String? errorText;

    final invalidChars = RegExp(r'[<>:"/\\|?*]');

    final result = await showDialog<String>(
      context: context,
      builder: (ctx) => StatefulBuilder(
        builder: (ctx, setDlgState) {
          void submit() {
            final v = ctrl.text.trim();
            if (v.isEmpty) {
              setDlgState(() => errorText = 'Введите имя файла');
              return;
            }
            if (invalidChars.hasMatch(v)) {
              setDlgState(() => errorText = 'Недопустимые символы в имени');
              return;
            }
            Navigator.of(ctx).pop(v);
          }

          return AlertDialog(
            title: const Text('Переименовать запись'),
            content: SizedBox(
              width: 380,
              child: TextField(
                controller: ctrl,
                autofocus: true,
                onSubmitted: (_) => submit(),
                onChanged: (_) {
                  if (errorText != null) {
                    setDlgState(() => errorText = null);
                  }
                },
                decoration: InputDecoration(
                  labelText: 'Новое имя',
                  suffixText: ext.isNotEmpty ? ext : null,
                  errorText: errorText,
                  filled: true,
                  border: OutlineInputBorder(
                    borderRadius: BorderRadius.circular(Md3eRadius.medium),
                    borderSide: BorderSide.none,
                  ),
                ),
              ),
            ),
            actions: [
              TextButton(
                onPressed: () => Navigator.of(ctx).pop(),
                child: const Text('Отмена'),
              ),
              FilledButton(
                onPressed: submit,
                child: const Text('Сохранить'),
              ),
            ],
          );
        },
      ),
    );

    ctrl.dispose();
    if (!mounted || result == null || result == baseName) return;

    final oldPath = entry.path;
    final newPath = widget.controller.renameRecording(entry, result);
    if (newPath != null && newPath.isNotEmpty) {
      setState(() {
        final oldThumb = _thumbCache.remove(oldPath);
        if (oldThumb != null) {
          _thumbCache[newPath] = oldThumb;
        }
        if (_selectedPath == oldPath) {
          _selectedPath = newPath;
        }
        if (_playingPath == oldPath) {
          _playingPath = newPath;
        }
      });
    }
  }

  Future<void> _showTrimDialog(
      BuildContext context, RecordingEntry entry) async {
    final totalMs = entry.durationMs.toDouble();
    RangeValues range = RangeValues(0, totalMs);
    await showDialog<void>(
      context: context,
      builder: (ctx) => StatefulBuilder(
        builder: (ctx, setDlgState) => AlertDialog(
          title: const Text('Обрезать без перекодирования'),
          content: SizedBox(
            width: 380,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Text(
                  entry.filename,
                  overflow: TextOverflow.ellipsis,
                  style: Theme.of(ctx).textTheme.bodySmall,
                ),
                const SizedBox(height: 16),
                RangeSlider(
                  values: range,
                  min: 0,
                  max: totalMs,
                  onChanged: (v) {
                    if (v.end - v.start >= 500) {
                      setDlgState(() => range = v);
                    }
                  },
                ),
                Row(
                  mainAxisAlignment: MainAxisAlignment.spaceBetween,
                  children: [
                    Text(
                      formatDurationMs(range.start.round()),
                      style: Md3eTypography.emphasizedLabelLarge(ctx).copyWith(
                        fontFeatures: Md3eTypography.tabular,
                      ),
                    ),
                    Text(
                      'Длина: ${formatDurationMs((range.end - range.start).round())}',
                      style: Theme.of(ctx).textTheme.bodySmall,
                    ),
                    Text(
                      formatDurationMs(range.end.round()),
                      style: Md3eTypography.emphasizedLabelLarge(ctx).copyWith(
                        fontFeatures: Md3eTypography.tabular,
                      ),
                    ),
                  ],
                ),
              ],
            ),
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.of(ctx).pop(),
              child: const Text('Отмена'),
            ),
            FilledButton.icon(
              icon: const Icon(Icons.content_cut_rounded, size: 18),
              label: const Text('Сохранить клип'),
              onPressed: () {
                Navigator.of(ctx).pop();
                widget.controller.trimRecording(
                  entry,
                  range.start.round(),
                  range.end.round(),
                );
              },
            ),
          ],
        ),
      ),
    );
  }

  Future<void> _confirmDelete(BuildContext context, RecordingEntry entry) async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: const Text('Удалить запись?'),
        content: Text('Файл «${entry.filename}» будет удалён безвозвратно.'),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(false),
            child: const Text('Отмена'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(ctx).pop(true),
            child: const Text('Удалить'),
          ),
        ],
      ),
    );
    if (!mounted) return;
    if (confirmed == true) {
      if (_playingPath == entry.path) {
        _stopInlinePlayer();
      }
      _thumbCache.remove(entry.path);
      widget.controller.deleteRecording(entry);
    }
  }
}

class _PreviewInspector extends StatelessWidget {
  const _PreviewInspector({
    required this.entry,
    required this.thumbPath,
    required this.textureId,
    required this.isPlayingInline,
    required this.playerPaused,
    required this.playerMuted,
    required this.playerSpeed,
    required this.isFullscreen,
    required this.playerPosMs,
    required this.playerDurMs,
    required this.onPlayInline,
    required this.onPlayFullscreen,
    required this.onTogglePause,
    required this.onToggleMute,
    required this.onCycleSpeed,
    required this.onSelectSpeed,
    required this.onSeekStart,
    required this.onSeekChanged,
    required this.onSeekEnd,
    required this.onToggleFullscreen,
    required this.onStopInline,
    required this.onOpenExternal,
    required this.onTrim,
    required this.onRename,
    required this.onReveal,
    required this.onDelete,
  });

  final RecordingEntry entry;
  final String? thumbPath;
  final int textureId;
  final bool isPlayingInline;
  final bool playerPaused;
  final bool playerMuted;
  final double playerSpeed;
  final bool isFullscreen;
  final int playerPosMs;
  final int playerDurMs;
  final VoidCallback onPlayInline;
  final VoidCallback onPlayFullscreen;
  final VoidCallback onTogglePause;
  final VoidCallback onToggleMute;
  final VoidCallback onCycleSpeed;
  final ValueChanged<double> onSelectSpeed;
  final ValueChanged<int> onSeekStart;
  final ValueChanged<int> onSeekChanged;
  final ValueChanged<int> onSeekEnd;
  final VoidCallback onToggleFullscreen;
  final VoidCallback onStopInline;
  final VoidCallback onOpenExternal;
  final VoidCallback? onTrim;
  final VoidCallback onRename;
  final VoidCallback onReveal;
  final VoidCallback onDelete;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final hasThumb = thumbPath != null;
    final safeMax = playerDurMs > 0 ? playerDurMs.toDouble() : 1.0;
    final safeVal =
        playerDurMs > 0 ? playerPosMs.clamp(0, playerDurMs).toDouble() : 0.0;

    return Container(
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(
        color: cs.surfaceContainerLow,
        borderRadius: BorderRadius.circular(Md3eRadius.largeIncreased),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Expanded(
            child: SingleChildScrollView(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  ClipRRect(
                    borderRadius: BorderRadius.circular(Md3eRadius.medium),
                    child: AspectRatio(
                      aspectRatio: 16 / 9,
                      child: isPlayingInline && textureId >= 0
                          ? GestureDetector(
                              onTap: onTogglePause,
                              onDoubleTap: onToggleFullscreen,
                              child: ColoredBox(
                                color: Colors.black,
                                child: Stack(
                                  fit: StackFit.expand,
                                  children: [
                                    FittedBox(
                                      fit: BoxFit.contain,
                                      child: SizedBox(
                                        width: entry.width > 0
                                            ? entry.width.toDouble()
                                            : 1280,
                                        height: entry.height > 0
                                            ? entry.height.toDouble()
                                            : 720,
                                        child: Texture(
                                          textureId: textureId,
                                          filterQuality: FilterQuality.medium,
                                        ),
                                      ),
                                    ),
                                    if (playerPaused)
                                      Center(
                                        child: Container(
                                          width: 44,
                                          height: 44,
                                          decoration: BoxDecoration(
                                            color: Colors.black
                                                .withValues(alpha: 0.6),
                                            shape: BoxShape.circle,
                                          ),
                                          child: const Icon(
                                            Icons.play_arrow_rounded,
                                            color: Colors.white,
                                            size: 28,
                                          ),
                                        ),
                                      ),
                                    Positioned(
                                      right: 6,
                                      bottom: 6,
                                      child: Material(
                                        color: Colors.black
                                            .withValues(alpha: 0.55),
                                        borderRadius: BorderRadius.circular(
                                            Md3eRadius.small),
                                        child: InkWell(
                                          onTap: onToggleFullscreen,
                                          borderRadius: BorderRadius.circular(
                                              Md3eRadius.small),
                                          child: Padding(
                                            padding: const EdgeInsets.all(4),
                                            child: Icon(
                                              isFullscreen
                                                  ? Icons
                                                      .fullscreen_exit_rounded
                                                  : Icons.fullscreen_rounded,
                                              color: Colors.white,
                                              size: 18,
                                            ),
                                          ),
                                        ),
                                      ),
                                    ),
                                  ],
                                ),
                              ),
                            )
                          : GestureDetector(
                              onTap: onPlayInline,
                              onDoubleTap: onPlayFullscreen,
                              child: Stack(
                                fit: StackFit.expand,
                                children: [
                                  if (hasThumb)
                                    Image.file(
                                      File(thumbPath!),
                                      fit: BoxFit.cover,
                                      gaplessPlayback: true,
                                    )
                                  else
                                    Container(
                                      color: cs.surfaceContainerHigh,
                                      child: Icon(
                                        entry.isAudio
                                            ? Icons.graphic_eq_rounded
                                            : Icons.videocam_rounded,
                                        size: 40,
                                        color: cs.onSurfaceVariant,
                                      ),
                                    ),
                                  if (entry.isVideo)
                                    Center(
                                      child: Container(
                                        width: 44,
                                        height: 44,
                                        decoration: BoxDecoration(
                                          color: Colors.black
                                              .withValues(alpha: 0.55),
                                          shape: BoxShape.circle,
                                        ),
                                        child: const Icon(
                                          Icons.play_arrow_rounded,
                                          color: Colors.white,
                                          size: 28,
                                        ),
                                      ),
                                    ),
                                ],
                              ),
                            ),
                    ),
                  ),
                  if (isPlayingInline) ...[
                    const SizedBox(height: 6),
                    Row(
                      children: [
                        IconButton(
                          onPressed: onTogglePause,
                          visualDensity: VisualDensity.compact,
                          padding: EdgeInsets.zero,
                          constraints: const BoxConstraints(
                              minWidth: 32, minHeight: 32),
                          tooltip: playerPaused ? 'Продолжить' : 'Пауза',
                          icon: Icon(
                            playerPaused
                                ? Icons.play_arrow_rounded
                                : Icons.pause_rounded,
                            size: 20,
                          ),
                        ),
                        Expanded(
                          child: SliderTheme(
                            data: SliderTheme.of(context).copyWith(
                              trackHeight: 3,
                              thumbShape: const RoundSliderThumbShape(
                                  enabledThumbRadius: 6),
                              overlayShape: const RoundSliderOverlayShape(
                                  overlayRadius: 12),
                            ),
                            child: Slider(
                              value: safeVal,
                              min: 0,
                              max: safeMax,
                              onChangeStart: (v) => onSeekStart(v.round()),
                              onChanged: (v) => onSeekChanged(v.round()),
                              onChangeEnd: (v) => onSeekEnd(v.round()),
                            ),
                          ),
                        ),
                        IconButton(
                          onPressed: onToggleFullscreen,
                          visualDensity: VisualDensity.compact,
                          padding: EdgeInsets.zero,
                          constraints: const BoxConstraints(
                              minWidth: 32, minHeight: 32),
                          tooltip: isFullscreen
                              ? 'Выйти из полноэкранного режима'
                              : 'На весь экран',
                          icon: Icon(
                            isFullscreen
                                ? Icons.fullscreen_exit_rounded
                                : Icons.fullscreen_rounded,
                            size: 19,
                          ),
                        ),
                        IconButton(
                          onPressed: onStopInline,
                          visualDensity: VisualDensity.compact,
                          padding: EdgeInsets.zero,
                          constraints: const BoxConstraints(
                              minWidth: 32, minHeight: 32),
                          tooltip: 'Закрыть плеер',
                          icon: const Icon(Icons.close_rounded, size: 18),
                        ),
                      ],
                    ),
                    Row(
                      children: [
                        IconButton(
                          onPressed: onToggleMute,
                          visualDensity: VisualDensity.compact,
                          padding: EdgeInsets.zero,
                          constraints: const BoxConstraints(
                              minWidth: 30, minHeight: 28),
                          tooltip: playerMuted
                              ? 'Включить звук (M)'
                              : 'Выключить звук (M)',
                          icon: Icon(
                            playerMuted
                                ? Icons.volume_off_rounded
                                : Icons.volume_up_rounded,
                            size: 18,
                            color: playerMuted
                                ? cs.error
                                : cs.onSurfaceVariant,
                          ),
                        ),
                        const SizedBox(width: 2),
                        PopupMenuButton<double>(
                          initialValue: playerSpeed,
                          tooltip: 'Скорость воспроизведения',
                          onSelected: onSelectSpeed,
                          position: PopupMenuPosition.under,
                          itemBuilder: (_) => [
                            for (final s in _speedSteps)
                              PopupMenuItem<double>(
                                value: s,
                                child: Text(
                                  _formatSpeed(s),
                                  style: const TextStyle(
                                    fontFeatures: Md3eTypography.tabular,
                                  ),
                                ),
                              ),
                          ],
                          child: Container(
                            padding: const EdgeInsets.symmetric(
                                horizontal: 8, vertical: 3),
                            decoration: BoxDecoration(
                              color: cs.surfaceContainerHigh,
                              borderRadius:
                                  BorderRadius.circular(Md3eRadius.full),
                            ),
                            child: Text(
                              _formatSpeed(playerSpeed),
                              style: Theme.of(context)
                                  .textTheme
                                  .labelSmall
                                  ?.copyWith(
                                    color: cs.onSurface,
                                    fontWeight: FontWeight.w600,
                                    fontFeatures: Md3eTypography.tabular,
                                  ),
                            ),
                          ),
                        ),
                        const Spacer(),
                        Text(
                          '${formatDurationMs(playerPosMs)} / ${formatDurationMs(playerDurMs)}',
                          style:
                              Theme.of(context).textTheme.labelSmall?.copyWith(
                                    color: cs.onSurfaceVariant,
                                    fontFeatures: Md3eTypography.tabular,
                                  ),
                        ),
                      ],
                    ),
                  ],
                  const SizedBox(height: 10),
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Expanded(
                        child: Text(
                          entry.filename,
                          maxLines: 2,
                          overflow: TextOverflow.ellipsis,
                          style: Md3eTypography.emphasizedTitleSmall(context),
                        ),
                      ),
                      const SizedBox(width: 4),
                      IconButton(
                        onPressed: onRename,
                        visualDensity: VisualDensity.compact,
                        padding: EdgeInsets.zero,
                        constraints: const BoxConstraints(
                            minWidth: 28, minHeight: 28),
                        tooltip: 'Переименовать',
                        icon: Icon(
                          Icons.edit_outlined,
                          size: 16,
                          color: cs.onSurfaceVariant,
                        ),
                      ),
                    ],
                  ),
                  const SizedBox(height: 8),
                  Builder(
                    builder: (context) {
                      final chips = <String>[
                        formatBytes(entry.sizeBytes),
                        if (entry.durationMs > 0)
                          formatDurationMs(entry.durationMs),
                        if (entry.width > 0 && entry.height > 0)
                          '${entry.width}×${entry.height}',
                        entry.extension.toUpperCase(),
                      ];
                      return Wrap(
                        spacing: 2,
                        runSpacing: 4,
                        children: [
                          for (int i = 0; i < chips.length; i++)
                            _MetaChip(
                              label: chips[i],
                              isFirst: i == 0,
                              isLast: i == chips.length - 1,
                            ),
                        ],
                      );
                    },
                  ),
                ],
              ),
            ),
          ),
          const SizedBox(height: 12),
          // Коннект-кнопка: слева свой плеер, справа сторонний
          Row(
            children: [
              Expanded(
                child: FilledButton.icon(
                  onPressed: isPlayingInline
                      ? onToggleFullscreen
                      : onPlayFullscreen,
                  style: FilledButton.styleFrom(
                    minimumSize: const Size(0, 40),
                    fixedSize: const Size.fromHeight(40),
                    tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                    visualDensity: VisualDensity.standard,
                    shape: const RoundedRectangleBorder(
                      borderRadius: BorderRadius.only(
                        topLeft: Radius.circular(20),
                        topRight: Radius.circular(6),
                        bottomLeft: Radius.circular(6),
                        bottomRight: Radius.circular(6),
                      ),
                    ),
                  ),
                  icon: Icon(
                    isPlayingInline
                        ? (playerPaused
                            ? Icons.play_arrow_rounded
                            : Icons.pause_rounded)
                        : Icons.play_arrow_rounded,
                    size: 18,
                  ),
                  label: Text(
                    entry.isVideo
                        ? (isPlayingInline
                            ? (playerPaused ? 'Дальше' : 'Пауза')
                            : 'Смотреть')
                        : 'Открыть',
                    overflow: TextOverflow.ellipsis,
                    maxLines: 1,
                  ),
                ),
              ),
              const SizedBox(width: 2),
              Tooltip(
                message: 'Открыть в стороннем плеере',
                child: FilledButton(
                  onPressed: onOpenExternal,
                  style: FilledButton.styleFrom(
                    minimumSize: const Size(44, 40),
                    fixedSize: const Size(44, 40),
                    tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                    visualDensity: VisualDensity.standard,
                    padding: EdgeInsets.zero,
                    shape: const RoundedRectangleBorder(
                      borderRadius: BorderRadius.only(
                        topLeft: Radius.circular(6),
                        topRight: Radius.circular(20),
                        bottomLeft: Radius.circular(6),
                        bottomRight: Radius.circular(6),
                      ),
                    ),
                  ),
                  child: const Icon(Icons.open_in_new_rounded, size: 18),
                ),
              ),
            ],
          ),
          const SizedBox(height: 2),
          if (onTrim != null) ...[
            FilledButton.tonalIcon(
              onPressed: onTrim,
              style: FilledButton.styleFrom(
                minimumSize: const Size(0, 40),
                fixedSize: const Size.fromHeight(40),
                tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                visualDensity: VisualDensity.standard,
                backgroundColor: cs.surfaceContainerHigh,
                foregroundColor: cs.onSurface,
                shape: RoundedRectangleBorder(
                  borderRadius: BorderRadius.circular(6),
                ),
              ),
              icon: const Icon(Icons.content_cut_rounded, size: 18),
              label: const Text(
                'Обрезать (мгновенно)',
                overflow: TextOverflow.ellipsis,
                maxLines: 1,
              ),
            ),
            const SizedBox(height: 2),
          ],
          Row(
            children: [
              Expanded(
                child: FilledButton.tonalIcon(
                  onPressed: onReveal,
                  style: FilledButton.styleFrom(
                    minimumSize: const Size(0, 40),
                    fixedSize: const Size.fromHeight(40),
                    tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                    visualDensity: VisualDensity.standard,
                    backgroundColor: cs.surfaceContainerHigh,
                    foregroundColor: cs.onSurface,
                    shape: const RoundedRectangleBorder(
                      borderRadius: BorderRadius.only(
                        topLeft: Radius.circular(6),
                        topRight: Radius.circular(6),
                        bottomLeft: Radius.circular(20),
                        bottomRight: Radius.circular(6),
                      ),
                    ),
                  ),
                  icon: const Icon(Icons.folder_outlined, size: 16),
                  label: const Text(
                    'Папка',
                    overflow: TextOverflow.ellipsis,
                    maxLines: 1,
                  ),
                ),
              ),
              const SizedBox(width: 2),
              IconButton.filledTonal(
                onPressed: onDelete,
                style: IconButton.styleFrom(
                  minimumSize: const Size(44, 40),
                  fixedSize: const Size(44, 40),
                  tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                  visualDensity: VisualDensity.standard,
                  padding: EdgeInsets.zero,
                  backgroundColor: cs.surfaceContainerHigh,
                  shape: const RoundedRectangleBorder(
                    borderRadius: BorderRadius.only(
                      topLeft: Radius.circular(6),
                      topRight: Radius.circular(6),
                      bottomLeft: Radius.circular(6),
                      bottomRight: Radius.circular(20),
                    ),
                  ),
                ),
                tooltip: 'Удалить',
                icon: Icon(Icons.delete_outline_rounded, color: cs.error),
              ),
            ],
          ),
        ],
      ),
    );
  }
}

class _FullscreenPlayerOverlay extends StatefulWidget {
  const _FullscreenPlayerOverlay({
    required this.entry,
    required this.textureId,
    required this.paused,
    required this.muted,
    required this.speed,
    required this.scrubbing,
    required this.positionMs,
    required this.durationMs,
    required this.trimInMs,
    required this.trimOutMs,
    required this.onTogglePause,
    required this.onSeekRelative,
    required this.onToggleMute,
    required this.onCycleSpeed,
    required this.onSelectSpeed,
    required this.onMarkIn,
    required this.onMarkOut,
    required this.onClearTrim,
    required this.onSaveTrim,
    required this.onSnapshot,
    required this.onStepFrame,
    required this.onCopyFile,
    required this.loopEnabled,
    required this.onToggleLoop,
    required this.onSeekStart,
    required this.onSeekChanged,
    required this.onSeekEnd,
    required this.onToggleFullscreen,
    required this.onOpenExternal,
    required this.onExitFullscreen,
  });

  final RecordingEntry entry;
  final int textureId;
  final bool paused;
  final bool muted;
  final double speed;
  final bool scrubbing;
  final int positionMs;
  final int durationMs;
  final int? trimInMs;
  final int? trimOutMs;
  final VoidCallback onTogglePause;
  final ValueChanged<int> onSeekRelative;
  final VoidCallback onToggleMute;
  final VoidCallback onCycleSpeed;
  final ValueChanged<double> onSelectSpeed;
  final VoidCallback onMarkIn;
  final VoidCallback onMarkOut;
  final VoidCallback onClearTrim;
  final VoidCallback onSaveTrim;
  final VoidCallback onSnapshot;
  final VoidCallback onStepFrame;
  final VoidCallback onCopyFile;
  final bool loopEnabled;
  final VoidCallback onToggleLoop;
  final ValueChanged<int> onSeekStart;
  final ValueChanged<int> onSeekChanged;
  final ValueChanged<int> onSeekEnd;
  final VoidCallback onToggleFullscreen;
  final VoidCallback onOpenExternal;
  final VoidCallback onExitFullscreen;

  @override
  State<_FullscreenPlayerOverlay> createState() =>
      _FullscreenPlayerOverlayState();
}

class _FullscreenPlayerOverlayState extends State<_FullscreenPlayerOverlay> {
  bool _controlsVisible = true;
  Timer? _hideTimer;
  final TransformationController _zoomCtrl = TransformationController();
  double _zoomScale = 1.0;

  @override
  void initState() {
    super.initState();
    _zoomCtrl.addListener(_onZoomChanged);
    _scheduleHide();
  }

  void _onZoomChanged() {
    final s = _zoomCtrl.value.getMaxScaleOnAxis();
    if ((s - _zoomScale).abs() > 0.01 && mounted) {
      setState(() => _zoomScale = s);
    }
  }

  void _resetZoom() {
    _zoomCtrl.value = Matrix4.identity();
    if (_zoomScale != 1.0 && mounted) {
      setState(() => _zoomScale = 1.0);
    }
  }

  void _stepSpeed(int delta) {
    const speeds = [0.5, 1.0, 1.5, 2.0];
    int idx = speeds.indexWhere((s) => (s - widget.speed).abs() < 0.1);
    if (idx < 0) idx = 1;
    final next = (idx + delta).clamp(0, speeds.length - 1);
    widget.onSelectSpeed(speeds[next]);
    _showControls();
  }

  @override
  void didUpdateWidget(covariant _FullscreenPlayerOverlay oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (widget.paused || widget.scrubbing) {
      _hideTimer?.cancel();
      if (!_controlsVisible) {
        _controlsVisible = true;
      }
    } else if (oldWidget.paused && !widget.paused ||
        oldWidget.scrubbing && !widget.scrubbing) {
      _scheduleHide();
    }
  }

  @override
  void dispose() {
    _hideTimer?.cancel();
    _zoomCtrl.removeListener(_onZoomChanged);
    _zoomCtrl.dispose();
    super.dispose();
  }

  void _showControls() {
    if (!_controlsVisible) {
      setState(() => _controlsVisible = true);
    }
    _scheduleHide();
  }

  void _scheduleHide() {
    _hideTimer?.cancel();
    if (widget.paused || widget.scrubbing) return;
    _hideTimer = Timer(const Duration(seconds: 3), () {
      if (!mounted || widget.paused || widget.scrubbing) return;
      setState(() => _controlsVisible = false);
    });
  }

  @override
  Widget build(BuildContext context) {
    final safeMax = widget.durationMs > 0 ? widget.durationMs.toDouble() : 1.0;
    final safeVal = widget.durationMs > 0
        ? widget.positionMs.clamp(0, widget.durationMs).toDouble()
        : 0.0;
    final videoW =
        widget.entry.width > 0 ? widget.entry.width.toDouble() : 1280.0;
    final videoH =
        widget.entry.height > 0 ? widget.entry.height.toDouble() : 720.0;

    final hasTrimMark = widget.trimInMs != null || widget.trimOutMs != null;
    final effectiveIn = widget.trimInMs ?? 0;
    final effectiveOut = widget.trimOutMs ?? widget.durationMs;
    final canSaveTrim = hasTrimMark &&
        widget.durationMs > 0 &&
        effectiveOut - effectiveIn >= 500;

    return CallbackShortcuts(
      bindings: <ShortcutActivator, VoidCallback>{
        const SingleActivator(LogicalKeyboardKey.escape):
            widget.onExitFullscreen,
        const SingleActivator(LogicalKeyboardKey.space): () {
          widget.onTogglePause();
          _showControls();
        },
        const SingleActivator(LogicalKeyboardKey.arrowLeft, shift: true): () {
          widget.onSeekRelative(-1000);
          _showControls();
        },
        const SingleActivator(LogicalKeyboardKey.arrowRight, shift: true): () {
          widget.onSeekRelative(1000);
          _showControls();
        },
        const SingleActivator(LogicalKeyboardKey.arrowLeft): () {
          widget.onSeekRelative(-5000);
          _showControls();
        },
        const SingleActivator(LogicalKeyboardKey.arrowRight): () {
          widget.onSeekRelative(5000);
          _showControls();
        },
        const SingleActivator(LogicalKeyboardKey.bracketLeft): () =>
            _stepSpeed(-1),
        const SingleActivator(LogicalKeyboardKey.bracketRight): () =>
            _stepSpeed(1),
        const SingleActivator(LogicalKeyboardKey.backspace): () {
          widget.onSelectSpeed(1.0);
          _showControls();
        },
        const SingleActivator(LogicalKeyboardKey.digit0): _resetZoom,
        const SingleActivator(LogicalKeyboardKey.keyS): () {
          widget.onSnapshot();
          _showControls();
        },
        const SingleActivator(LogicalKeyboardKey.period): () {
          widget.onStepFrame();
          _showControls();
        },
        const SingleActivator(LogicalKeyboardKey.keyC): () {
          widget.onCopyFile();
          _showControls();
        },
        const SingleActivator(LogicalKeyboardKey.keyL): () {
          widget.onToggleLoop();
          _showControls();
        },
        const SingleActivator(LogicalKeyboardKey.keyM): () {
          widget.onToggleMute();
          _showControls();
        },
        const SingleActivator(LogicalKeyboardKey.keyF):
            widget.onToggleFullscreen,
      },
      child: Focus(
        autofocus: true,
        child: Material(
          color: Colors.black,
          child: MouseRegion(
            onEnter: (_) => _showControls(),
            onHover: (_) => _showControls(),
            child: Stack(
              fit: StackFit.expand,
              children: [
                GestureDetector(
                  behavior: HitTestBehavior.opaque,
                  onTap: () {
                    widget.onTogglePause();
                    _showControls();
                  },
                  onDoubleTap: _resetZoom,
                  child: InteractiveViewer(
                    transformationController: _zoomCtrl,
                    minScale: 1.0,
                    maxScale: 8.0,
                    panEnabled: _zoomScale > 1.01,
                    scaleEnabled: true,
                    clipBehavior: Clip.hardEdge,
                    child: Center(
                      child: FittedBox(
                        fit: BoxFit.contain,
                        child: SizedBox(
                          width: videoW,
                          height: videoH,
                          child: Texture(
                            textureId: widget.textureId,
                            filterQuality: _zoomScale > 1.01
                                ? FilterQuality.none
                                : FilterQuality.medium,
                          ),
                        ),
                      ),
                    ),
                  ),
                ),
                if (_zoomScale > 1.01)
                  Positioned(
                    top: 16,
                    right: 16,
                    child: GestureDetector(
                      onTap: _resetZoom,
                      child: Container(
                        padding: const EdgeInsets.symmetric(
                            horizontal: 10, vertical: 5),
                        decoration: BoxDecoration(
                          color: Colors.black.withValues(alpha: 0.65),
                          borderRadius: BorderRadius.circular(Md3eRadius.full),
                        ),
                        child: Text(
                          '${(_zoomScale * 100).round()}%  (0 / 2×клик сброс)',
                          style: const TextStyle(
                            color: Colors.white,
                            fontSize: 11,
                            fontWeight: FontWeight.w500,
                          ),
                        ),
                      ),
                    ),
                  ),
                if (widget.paused)
                  IgnorePointer(
                    child: Center(
                      child: Container(
                        width: 68,
                        height: 68,
                        decoration: BoxDecoration(
                          color: Colors.black.withValues(alpha: 0.55),
                          shape: BoxShape.circle,
                        ),
                        child: const Icon(
                          Icons.play_arrow_rounded,
                          color: Colors.white,
                          size: 42,
                        ),
                      ),
                    ),
                  ),
                Positioned(
                  left: 0,
                  right: 0,
                  bottom: 0,
                  child: IgnorePointer(
                    ignoring: !_controlsVisible,
                    child: AnimatedOpacity(
                      duration: const Duration(milliseconds: 180),
                      opacity: _controlsVisible ? 1.0 : 0.0,
                      child: Container(
                        padding: const EdgeInsets.fromLTRB(20, 28, 20, 16),
                        decoration: BoxDecoration(
                          gradient: LinearGradient(
                            begin: Alignment.topCenter,
                            end: Alignment.bottomCenter,
                            colors: [
                              Colors.transparent,
                              Colors.black.withValues(alpha: 0.85),
                            ],
                          ),
                        ),
                        child: Column(
                          mainAxisSize: MainAxisSize.min,
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          children: [
                            Row(
                              children: [
                                Expanded(
                                  child: Text(
                                    widget.entry.filename,
                                    maxLines: 1,
                                    overflow: TextOverflow.ellipsis,
                                    style: const TextStyle(
                                      color: Colors.white,
                                      fontSize: 13,
                                      fontWeight: FontWeight.w500,
                                    ),
                                  ),
                                ),
                                if (hasTrimMark) ...[
                                  const SizedBox(width: 10),
                                  Container(
                                    padding: const EdgeInsets.symmetric(
                                        horizontal: 10, vertical: 3),
                                    decoration: BoxDecoration(
                                      color:
                                          Colors.white.withValues(alpha: 0.14),
                                      borderRadius: BorderRadius.circular(
                                          Md3eRadius.full),
                                    ),
                                    child: Text(
                                      'In ${formatDurationMs(effectiveIn)}  Out ${formatDurationMs(effectiveOut)}  (${formatDurationMs((effectiveOut - effectiveIn).clamp(0, widget.durationMs))})',
                                      style: TextStyle(
                                        color: Colors.white
                                            .withValues(alpha: 0.92),
                                        fontSize: 11,
                                        fontFeatures: Md3eTypography.tabular,
                                      ),
                                    ),
                                  ),
                                ],
                              ],
                            ),
                            const SizedBox(height: 6),
                            Row(
                              children: [
                                IconButton(
                                  onPressed: () {
                                    widget.onTogglePause();
                                    _showControls();
                                  },
                                  color: Colors.white,
                                  tooltip: widget.paused
                                      ? 'Продолжить (Space)'
                                      : 'Пауза (Space)',
                                  icon: Icon(
                                    widget.paused
                                        ? Icons.play_arrow_rounded
                                        : Icons.pause_rounded,
                                    size: 26,
                                  ),
                                ),
                                Expanded(
                                  child: LayoutBuilder(
                                    builder: (context, constraints) {
                                      final trackW =
                                          constraints.maxWidth - 28.0;
                                      final showRange = hasTrimMark &&
                                          widget.durationMs > 0 &&
                                          trackW > 0;
                                      final inFrac = (effectiveIn /
                                              widget.durationMs
                                                  .clamp(1, 1 << 30))
                                          .clamp(0.0, 1.0);
                                      final outFrac = (effectiveOut /
                                              widget.durationMs
                                                  .clamp(1, 1 << 30))
                                          .clamp(0.0, 1.0);
                                      return Stack(
                                        alignment: Alignment.center,
                                        children: [
                                          if (showRange)
                                            Positioned(
                                              left: 14 + trackW * inFrac,
                                              width: (trackW *
                                                      (outFrac - inFrac))
                                                  .clamp(2.0, trackW),
                                              height: 6,
                                              child: IgnorePointer(
                                                child: DecoratedBox(
                                                  decoration: BoxDecoration(
                                                    color: Theme.of(context)
                                                        .colorScheme
                                                        .primary
                                                        .withValues(
                                                            alpha: 0.72),
                                                    borderRadius:
                                                        BorderRadius.circular(
                                                            3),
                                                  ),
                                                ),
                                              ),
                                            ),
                                          SliderTheme(
                                            data: SliderTheme.of(context)
                                                .copyWith(
                                              activeTrackColor: Colors.white,
                                              inactiveTrackColor: Colors.white
                                                  .withValues(alpha: 0.28),
                                              thumbColor: Colors.white,
                                              overlayColor: Colors.white
                                                  .withValues(alpha: 0.16),
                                              trackHeight: 4,
                                              thumbShape:
                                                  const RoundSliderThumbShape(
                                                enabledThumbRadius: 7,
                                              ),
                                            ),
                                            child: Slider(
                                              value: safeVal,
                                              min: 0,
                                              max: safeMax,
                                              onChangeStart: (v) {
                                                _hideTimer?.cancel();
                                                widget.onSeekStart(v.round());
                                              },
                                              onChanged: (v) => widget
                                                  .onSeekChanged(v.round()),
                                              onChangeEnd: (v) {
                                                widget.onSeekEnd(v.round());
                                                _scheduleHide();
                                              },
                                            ),
                                          ),
                                        ],
                                      );
                                    },
                                  ),
                                ),
                                const SizedBox(width: 8),
                                Text(
                                  '${formatDurationMs(widget.positionMs)} / ${formatDurationMs(widget.durationMs)}',
                                  style: TextStyle(
                                    color: Colors.white.withValues(alpha: 0.9),
                                    fontSize: 12,
                                    fontFeatures: Md3eTypography.tabular,
                                  ),
                                ),
                                const SizedBox(width: 8),
                                IconButton(
                                  onPressed: () {
                                    widget.onToggleMute();
                                    _showControls();
                                  },
                                  color: Colors.white,
                                  tooltip: widget.muted
                                      ? 'Включить звук (M)'
                                      : 'Выключить звук (M)',
                                  icon: Icon(
                                    widget.muted
                                        ? Icons.volume_off_rounded
                                        : Icons.volume_up_rounded,
                                    size: 20,
                                  ),
                                ),
                                PopupMenuButton<double>(
                                  initialValue: widget.speed,
                                  tooltip: 'Скорость',
                                  onSelected: (s) {
                                    widget.onSelectSpeed(s);
                                    _showControls();
                                  },
                                  position: PopupMenuPosition.over,
                                  itemBuilder: (_) => [
                                    for (final s in _speedSteps)
                                      PopupMenuItem<double>(
                                        value: s,
                                        child: Text(
                                          _formatSpeed(s),
                                          style: const TextStyle(
                                            fontFeatures:
                                                Md3eTypography.tabular,
                                          ),
                                        ),
                                      ),
                                  ],
                                  child: Container(
                                    height: 32,
                                    padding: const EdgeInsets.symmetric(
                                        horizontal: 10),
                                    alignment: Alignment.center,
                                    decoration: BoxDecoration(
                                      color:
                                          Colors.white.withValues(alpha: 0.16),
                                      borderRadius: BorderRadius.circular(
                                          Md3eRadius.full),
                                    ),
                                    child: Text(
                                      _formatSpeed(widget.speed),
                                      style: const TextStyle(
                                        color: Colors.white,
                                        fontSize: 12,
                                        fontWeight: FontWeight.w600,
                                        fontFeatures: Md3eTypography.tabular,
                                      ),
                                    ),
                                  ),
                                ),
                                const SizedBox(width: 8),
                                // Коннект-группа отметок In / Out / Сохранить клип
                                Row(
                                  mainAxisSize: MainAxisSize.min,
                                  children: [
                                    _OverlayPillButton(
                                      label: 'In',
                                      tooltip: 'Начало клипа (текущая позиция)',
                                      active: widget.trimInMs != null,
                                      borderRadius:
                                          const BorderRadius.horizontal(
                                        left: Radius.circular(Md3eRadius.full),
                                        right: Radius.circular(4),
                                      ),
                                      onPressed: () {
                                        widget.onMarkIn();
                                        _showControls();
                                      },
                                    ),
                                    const SizedBox(width: 2),
                                    _OverlayPillButton(
                                      label: 'Out',
                                      tooltip: 'Конец клипа (текущая позиция)',
                                      active: widget.trimOutMs != null,
                                      borderRadius: canSaveTrim || hasTrimMark
                                          ? const BorderRadius.all(
                                              Radius.circular(4))
                                          : const BorderRadius.horizontal(
                                              left: Radius.circular(4),
                                              right: Radius.circular(
                                                  Md3eRadius.full),
                                            ),
                                      onPressed: () {
                                        widget.onMarkOut();
                                        _showControls();
                                      },
                                    ),
                                    if (canSaveTrim) ...[
                                      const SizedBox(width: 2),
                                      _OverlayPillButton(
                                        icon: Icons.content_cut_rounded,
                                        label: 'Сохранить',
                                        tooltip:
                                            'Сохранить обрезанный клип без перекодирования',
                                        active: true,
                                        borderRadius: const BorderRadius.all(
                                            Radius.circular(4)),
                                        onPressed: () {
                                          widget.onSaveTrim();
                                          _showControls();
                                        },
                                      ),
                                    ],
                                    if (hasTrimMark) ...[
                                      const SizedBox(width: 2),
                                      _OverlayPillButton(
                                        icon: Icons.close_rounded,
                                        tooltip: 'Сбросить метки In/Out',
                                        active: false,
                                        borderRadius:
                                            const BorderRadius.horizontal(
                                          left: Radius.circular(4),
                                          right:
                                              Radius.circular(Md3eRadius.full),
                                        ),
                                        onPressed: () {
                                          widget.onClearTrim();
                                          _showControls();
                                        },
                                      ),
                                    ],
                                  ],
                                ),
                                const SizedBox(width: 8),
                                Tooltip(
                                  message: 'Открыть в стороннем плеере',
                                  child: IconButton.filledTonal(
                                    onPressed: widget.onOpenExternal,
                                    style: IconButton.styleFrom(
                                      backgroundColor:
                                          Colors.white.withValues(alpha: 0.16),
                                      foregroundColor: Colors.white,
                                      minimumSize: const Size(38, 38),
                                      shape: const RoundedRectangleBorder(
                                        borderRadius: BorderRadius.horizontal(
                                          left:
                                              Radius.circular(Md3eRadius.full),
                                          right: Radius.circular(6),
                                        ),
                                      ),
                                    ),
                                    icon: const Icon(
                                      Icons.open_in_new_rounded,
                                      size: 18,
                                    ),
                                  ),
                                ),
                                const SizedBox(width: 2),
                                Tooltip(
                                  message: 'Свернуть в инспектор (F)',
                                  child: IconButton.filledTonal(
                                    onPressed: widget.onToggleFullscreen,
                                    style: IconButton.styleFrom(
                                      backgroundColor:
                                          Colors.white.withValues(alpha: 0.16),
                                      foregroundColor: Colors.white,
                                      minimumSize: const Size(38, 38),
                                      shape: const RoundedRectangleBorder(
                                        borderRadius:
                                            BorderRadius.all(Radius.circular(6)),
                                      ),
                                    ),
                                    icon: const Icon(
                                      Icons.fullscreen_exit_rounded,
                                      size: 19,
                                    ),
                                  ),
                                ),
                                const SizedBox(width: 2),
                                Tooltip(
                                  message: 'Закрыть плеер (Esc)',
                                  child: IconButton.filledTonal(
                                    onPressed: widget.onExitFullscreen,
                                    style: IconButton.styleFrom(
                                      backgroundColor:
                                          Colors.white.withValues(alpha: 0.16),
                                      foregroundColor: Colors.white,
                                      minimumSize: const Size(38, 38),
                                      shape: const RoundedRectangleBorder(
                                        borderRadius: BorderRadius.horizontal(
                                          left: Radius.circular(6),
                                          right:
                                              Radius.circular(Md3eRadius.full),
                                        ),
                                      ),
                                    ),
                                    icon: const Icon(
                                      Icons.close_rounded,
                                      size: 20,
                                    ),
                                  ),
                                ),
                              ],
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _OverlayPillButton extends StatelessWidget {
  const _OverlayPillButton({
    this.icon,
    this.label,
    required this.tooltip,
    required this.active,
    required this.borderRadius,
    required this.onPressed,
  });

  final IconData? icon;
  final String? label;
  final String tooltip;
  final bool active;
  final BorderRadius borderRadius;
  final VoidCallback onPressed;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final bg = active ? cs.primary : Colors.white.withValues(alpha: 0.16);
    final fg = active ? cs.onPrimary : Colors.white;
    return Tooltip(
      message: tooltip,
      child: Material(
        color: bg,
        borderRadius: borderRadius,
        child: InkWell(
          onTap: onPressed,
          borderRadius: borderRadius,
          child: Container(
            height: 32,
            padding: EdgeInsets.symmetric(horizontal: label != null ? 10 : 7),
            alignment: Alignment.center,
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                if (icon != null) Icon(icon, size: 15, color: fg),
                if (icon != null && label != null) const SizedBox(width: 4),
                if (label != null)
                  Text(
                    label!,
                    style: TextStyle(
                      color: fg,
                      fontSize: 12,
                      fontWeight: FontWeight.w600,
                    ),
                  ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class _MetaChip extends StatelessWidget {
  const _MetaChip({
    required this.label,
    this.isFirst = true,
    this.isLast = true,
  });
  final String label;
  final bool isFirst;
  final bool isLast;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 4),
      decoration: BoxDecoration(
        color: cs.surfaceContainerHigh,
        borderRadius: BorderRadius.horizontal(
          left: Radius.circular(isFirst ? Md3eRadius.full : 5),
          right: Radius.circular(isLast ? Md3eRadius.full : 5),
        ),
      ),
      child: Text(
        label,
        style: Theme.of(context).textTheme.labelSmall?.copyWith(
              color: cs.onSurfaceVariant,
              fontFeatures: Md3eTypography.tabular,
            ),
      ),
    );
  }
}

class _RecordingTile extends StatelessWidget {
  const _RecordingTile({
    required this.entry,
    required this.selected,
    this.isFirst = true,
    this.isLast = true,
    required this.thumbPath,
    required this.onSelect,
    required this.onDoubleTap,
    required this.onPlay,
  });

  final RecordingEntry entry;
  final bool selected;
  final bool isFirst;
  final bool isLast;
  final String? thumbPath;
  final VoidCallback onSelect;
  final VoidCallback onDoubleTap;
  final VoidCallback onPlay;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final hasThumb = thumbPath != null;
    final meta = <String>[
      formatBytes(entry.sizeBytes),
      if (entry.durationMs > 0) formatDurationMs(entry.durationMs),
      if (entry.width > 0 && entry.height > 0) '${entry.width}×${entry.height}',
    ].join(', ');

    return GestureDetector(
      behavior: HitTestBehavior.translucent,
      onDoubleTap: onDoubleTap,
      child: ExpressivePressable(
        onTap: onSelect,
        builder: (ctx, hovered, pressed) => AnimatedContainer(
          duration: const Duration(milliseconds: 140),
          padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
          decoration: BoxDecoration(
            color: selected
                ? cs.secondaryContainer
                : (hovered ? cs.surfaceContainerHigh : cs.surfaceContainerLow),
            borderRadius: BorderRadius.vertical(
              top: Radius.circular(isFirst ? 18 : 6),
              bottom: Radius.circular(isLast ? 18 : 6),
            ),
          ),
          child: Row(
            children: [
              ClipRRect(
                borderRadius: BorderRadius.circular(Md3eRadius.small),
                child: SizedBox(
                  width: 68,
                  height: 38,
                  child: hasThumb
                      ? Image.file(
                          File(thumbPath!),
                          fit: BoxFit.cover,
                          gaplessPlayback: true,
                        )
                      : Container(
                          color: cs.surfaceContainerHigh,
                          child: Icon(
                            entry.isAudio
                                ? Icons.graphic_eq_rounded
                                : Icons.videocam_rounded,
                            size: 20,
                            color: cs.onSurfaceVariant,
                          ),
                        ),
                ),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      entry.filename,
                      overflow: TextOverflow.ellipsis,
                      style: Md3eTypography.emphasizedTitleSmall(ctx),
                    ),
                    const SizedBox(height: 2),
                    Text(
                      meta,
                      overflow: TextOverflow.ellipsis,
                      style: Theme.of(ctx).textTheme.bodySmall?.copyWith(
                            color: cs.onSurfaceVariant,
                            fontFeatures: Md3eTypography.tabular,
                          ),
                    ),
                  ],
                ),
              ),
              IconButton(
                onPressed: onPlay,
                tooltip: 'Открыть',
                icon: Icon(
                  Icons.play_arrow_rounded,
                  color:
                      selected ? cs.onSecondaryContainer : cs.onSurfaceVariant,
                ),
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _EmptyLibrary extends StatelessWidget {
  const _EmptyLibrary({required this.isAll, this.hasSearch = false});
  final bool isAll;
  final bool hasSearch;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    return Center(
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(
            hasSearch ? Icons.search_off_rounded : Icons.video_library_outlined,
            size: 48,
            color: cs.onSurfaceVariant.withValues(alpha: 0.6),
          ),
          const SizedBox(height: 12),
          Text(
            hasSearch
                ? 'Ничего не найдено'
                : (isAll ? 'Пока нет записей' : 'В этой категории пусто'),
            style: Md3eTypography.emphasizedTitleSmall(context)
                .copyWith(color: cs.onSurfaceVariant),
          ),
          const SizedBox(height: 4),
          Text(
            hasSearch
                ? 'Попробуйте изменить поисковый запрос'
                : 'Нажмите F9 или кнопку «Начать запись» в Студии',
            style: Theme.of(context)
                .textTheme
                .bodySmall
                ?.copyWith(color: cs.onSurfaceVariant),
          ),
        ],
      ),
    );
  }
}
