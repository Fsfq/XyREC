import 'dart:math' as math;
import 'package:flutter/material.dart';
import '../ffi/recx_controller.dart';
import '../theme/md3e_tokens.dart';
import '../widgets/audio_meter.dart';
import '../widgets/md3e_button_group.dart';
import '../widgets/md3e_shapes.dart';
import '../widgets/md3e_slider.dart';
import '../widgets/preview_stage.dart';
import '../widgets/spring_motion.dart';

class StudioScreen extends StatefulWidget {
  const StudioScreen({
    super.key,
    required this.controller,
  });

  final RecXController controller;

  @override
  State<StudioScreen> createState() => _StudioScreenState();
}

class _StudioScreenState extends State<StudioScreen> {
  bool _showInspector = true;

  @override
  Widget build(BuildContext context) {
    final controller = widget.controller;
    final cs = Theme.of(context).colorScheme;
    final cfg = controller.config;
    final tel = controller.telemetry;
    final locked = tel.isActive;
    final isAudio = cfg.mode == CaptureMode.audioOnly;

    return Row(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Expanded(
          child: Padding(
            padding: const EdgeInsets.fromLTRB(16, 8, 12, 16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Row(
                  crossAxisAlignment: CrossAxisAlignment.center,
                  children: [
                    Expanded(
                      child: SingleChildScrollView(
                        scrollDirection: Axis.horizontal,
                        child: Row(
                          children: [
                            SizedBox(
                              width: 448,
                              child: Md3eConnectedButtonGroup<_StudioMode>(
                                enabled: !locked,
                                height: 38,
                                selected: cfg.replayMode &&
                                        cfg.mode != CaptureMode.audioOnly
                                    ? _StudioMode.replay
                                    : switch (cfg.mode) {
                                        CaptureMode.display =>
                                          _StudioMode.display,
                                        CaptureMode.window =>
                                          _StudioMode.window,
                                        CaptureMode.audioOnly =>
                                          _StudioMode.audioOnly,
                                      },
                                onSelected: (m) {
                                  switch (m) {
                                    case _StudioMode.display:
                                      controller.setMode(
                                        CaptureMode.display,
                                        replayMode: false,
                                      );
                                      break;
                                    case _StudioMode.window:
                                      controller.setMode(
                                        CaptureMode.window,
                                        replayMode: false,
                                      );
                                      break;
                                    case _StudioMode.replay:
                                      controller.setMode(
                                        cfg.mode == CaptureMode.audioOnly
                                            ? CaptureMode.display
                                            : cfg.mode,
                                        replayMode: true,
                                      );
                                      break;
                                    case _StudioMode.audioOnly:
                                      controller.setMode(
                                        CaptureMode.audioOnly,
                                        replayMode: false,
                                      );
                                      break;
                                  }
                                },
                                options: const [
                                  ConnectedGroupOption(
                                    value: _StudioMode.display,
                                    label: 'Экран',
                                    icon: Icons.desktop_windows_outlined,
                                    selectedIcon: Icons.desktop_windows_rounded,
                                  ),
                                  ConnectedGroupOption(
                                    value: _StudioMode.window,
                                    label: 'Окно',
                                    icon: Icons.web_asset_outlined,
                                    selectedIcon: Icons.web_asset_rounded,
                                  ),
                                  ConnectedGroupOption(
                                    value: _StudioMode.replay,
                                    label: 'Момент',
                                    icon: Icons.history_rounded,
                                    selectedIcon: Icons.history_rounded,
                                    tooltip:
                                        'Удачный кадр: кольцо последних сек (F8)',
                                  ),
                                  ConnectedGroupOption(
                                    value: _StudioMode.audioOnly,
                                    label: 'Аудио',
                                    icon: Icons.graphic_eq_outlined,
                                    selectedIcon: Icons.graphic_eq_rounded,
                                  ),
                                ],
                              ),
                            ),
                            const SizedBox(width: 8),
                            Md3eStandardButtonGroup(
                              height: 38,
                              actions: [
                                StandardGroupAction(
                                  icon: Icons.refresh_rounded,
                                  tooltip: 'Обновить источники',
                                  onPressed: controller.refreshSources,
                                ),
                                if (!isAudio)
                                  StandardGroupAction(
                                    icon: controller.previewEnabled
                                        ? Icons.visibility_rounded
                                        : Icons.visibility_off_rounded,
                                    tooltip: controller.previewEnabled
                                        ? 'Скрыть превью'
                                        : 'Показать превью',
                                    selected: !controller.previewEnabled,
                                    onPressed: controller.togglePreviewEnabled,
                                  ),
                              ],
                            ),
                          ],
                        ),
                      ),
                    ),
                    const SizedBox(width: 8),
                    Tooltip(
                      message: _showInspector
                          ? 'Скрыть панель параметров'
                          : 'Показать панель параметров',
                      child: ExpressivePressable(
                        onTap: () =>
                            setState(() => _showInspector = !_showInspector),
                        builder: (ctx, hovered, pressed) => Container(
                          width: 44,
                          height: 38,
                          decoration: BoxDecoration(
                            color: hovered
                                ? cs.onSurface.withValues(alpha: 0.08)
                                : Colors.transparent,
                            borderRadius: BorderRadius.circular(Md3eRadius.full),
                          ),
                          child: Icon(
                            _showInspector
                                ? Icons.menu_open_rounded
                                : Icons.menu_rounded,
                            color: cs.onSurfaceVariant,
                            size: 22,
                          ),
                        ),
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 12),

                Expanded(
                  child: RepaintBoundary(
                    child: PreviewStage(controller: controller),
                  ),
                ),

                const SizedBox(height: 12),

                RepaintBoundary(
                  child: _TransportBar(controller: controller),
                ),
              ],
            ),
          ),
        ),

        AnimatedContainer(
          duration: const Duration(milliseconds: 240),
          curve: Curves.easeOutCubic,
          width: _showInspector ? 304 : 0,
          clipBehavior: Clip.hardEdge,
          decoration: BoxDecoration(
            color: cs.surface,
          ),
          child: OverflowBox(
            alignment: Alignment.topLeft,
            minWidth: 304,
            maxWidth: 304,
            child: SingleChildScrollView(
              padding: const EdgeInsets.all(16),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  _SourceSection(controller: controller),
                  if (!isAudio && cfg.replayMode) ...[
                    const SizedBox(height: 12),
                    Text(
                      'Буфер момента (сохранить: F8)',
                      style: Theme.of(context)
                          .textTheme
                          .labelMedium
                          ?.copyWith(color: cs.onSurfaceVariant),
                    ),
                    const SizedBox(height: 6),
                    Md3eConnectedButtonGroup<int>(
                      enabled: !locked,
                      height: 34,
                      selected: cfg.replayBufferSec,
                      onSelected: (sec) => controller.updateConfig(
                        cfg.copyWith(replayBufferSec: sec),
                      ),
                      options: const [
                        ConnectedGroupOption(value: 30, label: '30 с'),
                        ConnectedGroupOption(value: 70, label: '70 с'),
                        ConnectedGroupOption(value: 120, label: '120 с'),
                      ],
                    ),
                  ],
                  if (!isAudio && controller.previewEnabled) ...[
                    const SizedBox(height: 12),
                    Text(
                      'Качество превью',
                      style: Theme.of(context)
                          .textTheme
                          .labelMedium
                          ?.copyWith(color: cs.onSurfaceVariant),
                    ),
                    const SizedBox(height: 6),
                    Md3eConnectedButtonGroup<PreviewQuality>(
                      height: 34,
                      selected: cfg.previewQuality,
                      onSelected: (pq) => controller.updateConfig(
                        cfg.copyWith(previewQuality: pq),
                      ),
                      options: const [
                        ConnectedGroupOption(
                          value: PreviewQuality.compressed,
                          label: 'Сжатое',
                          tooltip: '640×360 минимум GPU',
                        ),
                        ConnectedGroupOption(
                          value: PreviewQuality.sharp,
                          label: 'Чёткое',
                          tooltip: '1280×720 чистое превью',
                        ),
                        ConnectedGroupOption(
                          value: PreviewQuality.exact,
                          label: 'Точно',
                          tooltip: 'Как запись: BT.709 NV12',
                        ),
                      ],
                    ),
                  ],
                  AnimatedSize(
                    duration: const Duration(milliseconds: 220),
                    curve: Curves.easeOutCubic,
                    alignment: Alignment.topCenter,
                    child: !isAudio
                        ? Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            children: [
                              const Divider(height: 28),
                              _VideoSection(controller: controller),
                            ],
                          )
                        : const SizedBox.shrink(),
                  ),
                  const Divider(height: 28),
                  RepaintBoundary(
                    child: _AudioSection(controller: controller),
                  ),
                ],
              ),
            ),
          ),
        ),
      ],
    );
  }
}

enum _StudioMode { display, window, replay, audioOnly }

class _TransportBar extends StatelessWidget {
  const _TransportBar({required this.controller});
  final RecXController controller;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final cfg = controller.config;

    return ValueListenableBuilder<TelemetrySnapshot>(
      valueListenable: controller.telemetryNotifier,
      builder: (context, tel, _) {
        final energy = math.max(tel.systemPeak, tel.micPeak);

        return Padding(
          padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 2),
          child: Row(
            children: [
              Expanded(
                child: Text(
                  controller.countdownRemaining > 0
                      ? 'Старт через ${controller.countdownRemaining}...'
                      : formatDurationMs(tel.elapsedMs),
                  style: Md3eTypography.emphasizedHeadlineSmall(context)
                      .copyWith(
                    color: tel.isRecording
                        ? cs.error
                        : controller.countdownRemaining > 0
                            ? cs.primary
                            : cs.onSurface,
                    fontFeatures: Md3eTypography.tabular,
                  ),
                ),
              ),
              Md3eStandardButtonGroup(
                height: 44,
                actions: [
                  StandardGroupAction(
                    icon: Icons.pause_rounded,
                    selectedIcon: Icons.play_arrow_rounded,
                    selected: tel.isPaused,
                    enabled: tel.isRecording || tel.isPaused,
                    tooltip: tel.isPaused ? 'Продолжить (F10)' : 'Пауза (F10)',
                    onPressed: controller.togglePause,
                  ),
                  if (cfg.mode != CaptureMode.audioOnly && cfg.replayMode)
                    StandardGroupAction(
                      icon: Icons.history_rounded,
                      enabled: tel.isRecording || tel.isPaused,
                      tooltip: 'Сохранить удачный кадр (F8)',
                      onPressed: controller.saveReplay,
                    ),
                  if (cfg.mode != CaptureMode.audioOnly)
                    StandardGroupAction(
                      icon: Icons.photo_camera_outlined,
                      tooltip: 'Скриншот PNG в буфер и файл (F11)',
                      onPressed: controller.takeScreenshot,
                    ),
                  StandardGroupAction(
                    icon: Icons.folder_open_rounded,
                    tooltip: 'Открыть папку',
                    onPressed: controller.openOutputFolder,
                  ),
                ],
              ),
              const SizedBox(width: 12),
              Md3eHeroRecordButton(
                state: tel.state,
                audioEnergy: energy,
                onPressed: controller.toggleRecording,
              ),
            ],
          ),
        );
      },
    );
  }
}

class _SourceSection extends StatelessWidget {
  const _SourceSection({required this.controller});
  final RecXController controller;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final cfg = controller.config;
    final src = controller.sources;
    final locked = controller.telemetry.isActive;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(
          switch (cfg.mode) {
            CaptureMode.display => 'Источник',
            CaptureMode.window => 'Окно',
            CaptureMode.audioOnly => 'Формат аудио',
          },
          style: Theme.of(context).textTheme.labelMedium?.copyWith(
                color: cs.onSurfaceVariant,
                fontWeight: FontWeight.w600,
              ),
        ),
        const SizedBox(height: 8),
        if (cfg.mode == CaptureMode.display)
          Container(
            decoration: BoxDecoration(
              color: cs.surfaceContainerHigh,
              borderRadius: BorderRadius.circular(Md3eRadius.medium),
            ),
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
            child: DropdownButtonHideUnderline(
              child: DropdownButton<int>(
                isExpanded: true,
                itemHeight: 48,
                dropdownColor: cs.surfaceContainerHighest,
                borderRadius: BorderRadius.circular(Md3eRadius.medium),
                value: src.monitors.any((m) => m.id == cfg.targetId)
                    ? cfg.targetId
                    : (src.monitors.isNotEmpty ? src.monitors.first.id : null),
                hint: const Text('Основной экран'),
                items: [
                  for (final m in src.monitors)
                    DropdownMenuItem(
                      value: m.id,
                      child: Row(
                        children: [
                          Icon(
                            Icons.monitor_rounded,
                            size: 18,
                            color: cs.onSurfaceVariant,
                          ),
                          const SizedBox(width: 10),
                          Expanded(
                            child: Column(
                              mainAxisAlignment: MainAxisAlignment.center,
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text(
                                  m.name.split(' (').first,
                                  overflow: TextOverflow.ellipsis,
                                  style: Theme.of(context)
                                      .textTheme
                                      .bodySmall
                                      ?.copyWith(fontWeight: FontWeight.w600),
                                ),
                                Text(
                                  '${m.width}x${m.height}, ${m.refreshHz} Гц',
                                  overflow: TextOverflow.ellipsis,
                                  style: Theme.of(context)
                                      .textTheme
                                      .labelSmall
                                      ?.copyWith(color: cs.onSurfaceVariant),
                                ),
                              ],
                            ),
                          ),
                        ],
                      ),
                    ),
                ],
                onChanged: locked
                    ? null
                    : (v) {
                        if (v != null) {
                          controller.updateConfig(cfg.copyWith(targetId: v));
                        }
                      },
              ),
            ),
          )
        else if (cfg.mode == CaptureMode.window)
          src.windows.isEmpty
              ? Container(
                  height: 38,
                  padding: const EdgeInsets.symmetric(horizontal: 12),
                  decoration: BoxDecoration(
                    color: cs.surfaceContainerHigh,
                    borderRadius: BorderRadius.circular(Md3eRadius.small),
                  ),
                  child: Row(
                    children: [
                      Expanded(
                        child: Text(
                          'Нет открытых окон',
                          style: Theme.of(context)
                              .textTheme
                              .bodySmall
                              ?.copyWith(color: cs.onSurfaceVariant),
                        ),
                      ),
                      IconButton(
                        visualDensity: VisualDensity.compact,
                        padding: EdgeInsets.zero,
                        constraints: const BoxConstraints(
                          minWidth: 28,
                          minHeight: 28,
                        ),
                        tooltip: 'Обновить список окон',
                        onPressed: locked ? null : controller.refreshSources,
                        icon: Icon(
                          Icons.refresh_rounded,
                          size: 16,
                          color: cs.onSurfaceVariant,
                        ),
                      ),
                    ],
                  ),
                )
              : _StyledDropdown<int>(
                  enabled: !locked,
                  value: src.windows.any((w) => w.id == cfg.targetId)
                      ? cfg.targetId
                      : src.windows.first.id,
                  hint: 'Выберите окно',
                  items: [
                    for (final w in src.windows)
                      DropdownMenuItem(
                        value: w.id,
                        child: Text(
                          '${w.processName} — ${w.title}',
                          overflow: TextOverflow.ellipsis,
                        ),
                      ),
                  ],
                  onChanged: (v) {
                    if (v != null) {
                      controller.updateConfig(cfg.copyWith(targetId: v));
                    }
                  },
                )
        else
          Md3eConnectedButtonGroup<AudioOnlyFormat>(
            enabled: !locked,
            height: 36,
            selected: cfg.audioOnlyFormat,
            onSelected: (fmt) =>
                controller.updateConfig(cfg.copyWith(audioOnlyFormat: fmt)),
            options: const [
              ConnectedGroupOption(
                value: AudioOnlyFormat.m4a,
                label: 'M4A',
              ),
              ConnectedGroupOption(
                value: AudioOnlyFormat.wav,
                label: 'WAV',
              ),
            ],
          ),
        if (cfg.mode != CaptureMode.audioOnly) ...[
          const SizedBox(height: 10),
          Row(
            children: [
              Expanded(
                child: _FlatToggleButton(
                  label: 'Курсор',
                  selected: cfg.captureCursor,
                  enabled: !locked,
                  isLeft: true,
                  onTap: () => controller.updateConfig(
                    cfg.copyWith(captureCursor: !cfg.captureCursor),
                  ),
                ),
              ),
              const SizedBox(width: 2),
              Expanded(
                child: _FlatToggleButton(
                  label: 'Без рамки',
                  selected: cfg.borderlessCapture,
                  enabled: !locked,
                  isLeft: false,
                  onTap: () => controller.updateConfig(
                    cfg.copyWith(borderlessCapture: !cfg.borderlessCapture),
                  ),
                ),
              ),
            ],
          ),
        ],
      ],
    );
  }
}

class _VideoSection extends StatelessWidget {
  const _VideoSection({required this.controller});
  final RecXController controller;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final cfg = controller.config;
    final locked = controller.telemetry.isActive;
    final monitors = controller.sources.monitors;
    final selectedMonitor = monitors.cast<MonitorInfo?>().firstWhere(
          (m) => m!.id == cfg.targetId,
          orElse: () => monitors.isNotEmpty ? monitors.first : null,
        );
    final rawHz = selectedMonitor?.refreshHz ?? 60;
    final maxFps = (rawHz > 0 ? rawHz : 60).clamp(30, 240);
    final effectiveFps = cfg.fps.clamp(15, maxFps);

    final activePreset = (cfg.resolution == ResolutionPreset.native &&
            cfg.codec == VideoCodec.hevc &&
            cfg.bitrateKbps >= 12000 &&
            cfg.encoderPreset == EncoderPreset.speed)
        ? 'games'
        : (cfg.resolution == ResolutionPreset.p1080 &&
                cfg.codec == VideoCodec.hevc &&
                cfg.bitrateKbps <= 7000 &&
                cfg.fps <= 30)
            ? 'compact'
            : (cfg.resolution == ResolutionPreset.native &&
                    cfg.codec == VideoCodec.h264 &&
                    cfg.bitrateKbps >= 10000 &&
                    cfg.encoderPreset == EncoderPreset.balanced)
                ? 'sharp'
                : '';

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          children: [
            Text(
              'Видео',
              style: Theme.of(context).textTheme.labelMedium?.copyWith(
                    color: cs.onSurfaceVariant,
                    fontWeight: FontWeight.w600,
                  ),
            ),
            const Spacer(),
            Text(
              '${(cfg.bitrateKbps / 1000).toStringAsFixed(0)} Мбит/с',
              style: Theme.of(context).textTheme.labelSmall?.copyWith(
                    color: cs.onSurfaceVariant,
                    fontFeatures: Md3eTypography.tabular,
                  ),
            ),
          ],
        ),
        const SizedBox(height: 10),
        Md3eConnectedButtonGroup<String>(
          enabled: !locked,
          height: 32,
          selected: activePreset,
          onSelected: (preset) {
            switch (preset) {
              case 'games':
                controller.updateConfig(cfg.copyWith(
                  resolution: ResolutionPreset.native,
                  fps: math.min(60, maxFps),
                  bitrateKbps: 14000,
                  codec: VideoCodec.hevc,
                  encoderPreset: EncoderPreset.speed,
                ));
              case 'compact':
                controller.updateConfig(cfg.copyWith(
                  resolution: ResolutionPreset.p1080,
                  fps: math.min(30, maxFps),
                  bitrateKbps: 6000,
                  codec: VideoCodec.hevc,
                  encoderPreset: EncoderPreset.balanced,
                ));
              case 'sharp':
                controller.updateConfig(cfg.copyWith(
                  resolution: ResolutionPreset.native,
                  fps: math.min(60, maxFps),
                  bitrateKbps: 12000,
                  codec: VideoCodec.h264,
                  encoderPreset: EncoderPreset.balanced,
                ));
            }
          },
          options: const [
            ConnectedGroupOption(value: 'games', label: 'Игры'),
            ConnectedGroupOption(value: 'compact', label: 'Компакт'),
            ConnectedGroupOption(value: 'sharp', label: 'Чётко'),
          ],
        ),
        const SizedBox(height: 10),
        Row(
          children: [
            Text(
              'Частота кадров',
              style: Theme.of(context).textTheme.labelSmall?.copyWith(
                    color: cs.onSurfaceVariant,
                    fontWeight: FontWeight.w600,
                  ),
            ),
            const Spacer(),
            Text(
              '$effectiveFps / $maxFps Гц',
              style: Theme.of(context).textTheme.labelSmall?.copyWith(
                    color: cs.onSurface,
                    fontWeight: FontWeight.w700,
                    fontFeatures: Md3eTypography.tabular,
                  ),
            ),
          ],
        ),
        const SizedBox(height: 6),
        Md3eSlider(
          value: effectiveFps.toDouble(),
          min: 15,
          max: maxFps.toDouble(),
          divisions: (maxFps - 15).clamp(1, 225),
          trackHeight: 8.0,
          handleHeight: 24.0,
          onChanged: locked
              ? null
              : (v) => controller.updateConfig(cfg.copyWith(fps: v.round())),
        ),
        const SizedBox(height: 10),
        _StyledDropdown<ResolutionPreset>(
          enabled: !locked,
          value: cfg.resolution,
          hint: 'Разрешение',
          items: const [
            DropdownMenuItem(
              value: ResolutionPreset.native,
              child: Text('Натив (исходное)'),
            ),
            DropdownMenuItem(
              value: ResolutionPreset.p1440,
              child: Text('1440p (QHD)'),
            ),
            DropdownMenuItem(
              value: ResolutionPreset.p1080,
              child: Text('1080p (Full HD)'),
            ),
            DropdownMenuItem(
              value: ResolutionPreset.p720,
              child: Text('720p (HD)'),
            ),
          ],
          onChanged: (res) {
            if (res != null) {
              controller.updateConfig(cfg.copyWith(resolution: res));
            }
          },
        ),
        const SizedBox(height: 8),
        Md3eConnectedButtonGroup<VideoCodec>(
          enabled: !locked,
          height: 34,
          selected: cfg.codec,
          onSelected: (codec) => controller.updateConfig(
            codec == VideoCodec.av1
                ? cfg.copyWith(
                    codec: codec,
                    replayMode: false,
                    experimentalMicroFmp4: false,
                  )
                : cfg.copyWith(codec: codec),
          ),
          options: const [
            ConnectedGroupOption(
              value: VideoCodec.h264,
              label: 'H.264',
              tooltip: 'Максимальная совместимость (браузеры, соцсети, монтаж)',
            ),
            ConnectedGroupOption(
              value: VideoCodec.hevc,
              label: 'HEVC',
              tooltip: 'Вдвое меньше размер файла при том же качестве (H.265)',
            ),
            ConnectedGroupOption(
              value: VideoCodec.av1,
              label: 'AV1',
              tooltip: 'Максимальное сжатие (RTX 40 / RX 7000 / Arc, авто-откат на HEVC)',
            ),
          ],
        ),
      ],
    );
  }
}

class _AudioSection extends StatelessWidget {
  const _AudioSection({required this.controller});
  final RecXController controller;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final cfg = controller.config;

    return ValueListenableBuilder<TelemetrySnapshot>(
      valueListenable: controller.telemetryNotifier,
      builder: (context, tel, _) {
        final locked = tel.isActive;
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              'Аудио',
              style: Theme.of(context).textTheme.labelMedium?.copyWith(
                    color: cs.onSurfaceVariant,
                    fontWeight: FontWeight.w600,
                  ),
            ),
            const SizedBox(height: 12),
            AudioMixerChannel(
              title: 'Система',
              subtitle: _deviceLabel(
                controller.sources.outputDevices,
                cfg.systemAudioDeviceId,
                'По умолчанию',
              ),
              icon: Icons.volume_up_rounded,
              mutedIcon: Icons.volume_off_rounded,
              enabled: cfg.recordSystemAudio,
              canToggle: !locked,
              volume: cfg.systemVolume,
              peak: tel.systemPeak,
              onToggleEnabled: () => controller.updateConfig(
                cfg.copyWith(recordSystemAudio: !cfg.recordSystemAudio),
              ),
              onVolumeChanged: (v) =>
                  controller.updateConfig(cfg.copyWith(systemVolume: v)),
            ),
            const SizedBox(height: 14),
            AudioMixerChannel(
              title: 'Микрофон',
              subtitle: _deviceLabel(
                controller.sources.inputDevices,
                cfg.micDeviceId,
                'По умолчанию',
              ),
              icon: Icons.mic_rounded,
              mutedIcon: Icons.mic_off_rounded,
              enabled: cfg.recordMic,
              canToggle: !locked,
              volume: cfg.micVolume,
              peak: tel.micPeak,
              onToggleEnabled: () => controller.updateConfig(
                cfg.copyWith(recordMic: !cfg.recordMic),
              ),
              onVolumeChanged: (v) =>
                  controller.updateConfig(cfg.copyWith(micVolume: v)),
            ),
          ],
        );
      },
    );
  }

  String _deviceLabel(
    List<AudioDeviceInfo> list,
    String id,
    String fallback,
  ) {
    if (id.isEmpty) {
      final def = list.where((d) => d.isDefault).firstOrNull;
      return def?.name ?? fallback;
    }
    return list.where((d) => d.id == id).firstOrNull?.name ?? fallback;
  }
}

class _FlatToggleButton extends StatelessWidget {
  const _FlatToggleButton({
    required this.label,
    required this.selected,
    required this.enabled,
    required this.isLeft,
    required this.onTap,
  });

  final String label;
  final bool selected;
  final bool enabled;
  final bool isLeft;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final radius = BorderRadius.horizontal(
      left: Radius.circular(isLeft ? 18 : Md3eRadius.small),
      right: Radius.circular(isLeft ? Md3eRadius.small : 18),
    );

    return ExpressivePressable(
      enabled: enabled,
      onTap: onTap,
      pressedScale: 0.965,
      hoverScale: 1.0,
      builder: (ctx, hovered, pressed) {
        final bg = selected ? cs.primary : cs.surfaceContainerHigh;
        final fg = selected ? cs.onPrimary : cs.onSurfaceVariant;
        return Opacity(
          opacity: enabled ? 1.0 : 0.45,
          child: SpringColor(
            color: bg,
            role: SpringRole.fastEffects,
            builder: (ctx, animBg, _) {
              return Container(
                height: 34,
                alignment: Alignment.center,
                decoration: BoxDecoration(
                  color: animBg,
                  borderRadius: radius,
                ),
                child: Text(
                  label,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: (selected
                          ? Md3eTypography.emphasizedLabelMedium(ctx)
                          : Theme.of(ctx).textTheme.labelMedium!)
                      .copyWith(color: fg),
                ),
              );
            },
          ),
        );
      },
    );
  }
}

class _StyledDropdown<T> extends StatelessWidget {
  const _StyledDropdown({
    required this.value,
    required this.items,
    required this.onChanged,
    required this.hint,
    this.enabled = true,
  });

  final T? value;
  final List<DropdownMenuItem<T>> items;
  final ValueChanged<T?> onChanged;
  final String hint;
  final bool enabled;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    return Opacity(
      opacity: enabled ? 1.0 : 0.5,
      child: Container(
        height: 40,
        padding: const EdgeInsets.symmetric(horizontal: 12),
        decoration: BoxDecoration(
          color: cs.surfaceContainerHigh,
          borderRadius: BorderRadius.circular(Md3eRadius.medium),
        ),
        child: DropdownButtonHideUnderline(
          child: DropdownButton<T>(
            value: value,
            isExpanded: true,
            hint: Text(
              hint,
              style: Theme.of(context)
                  .textTheme
                  .bodyMedium
                  ?.copyWith(color: cs.onSurfaceVariant),
            ),
            dropdownColor: cs.surfaceContainerHighest,
            borderRadius: BorderRadius.circular(Md3eRadius.medium),
            icon: Icon(Icons.expand_more_rounded, color: cs.onSurfaceVariant),
            style: Theme.of(context)
                .textTheme
                .bodySmall
                ?.copyWith(color: cs.onSurface),
            items: items,
            onChanged: enabled ? onChanged : null,
          ),
        ),
      ),
    );
  }
}
