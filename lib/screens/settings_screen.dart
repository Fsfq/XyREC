import 'dart:io';

import 'package:flutter/material.dart';
import '../ffi/recx_controller.dart';
import '../services/update_service.dart';
import '../theme/md3e_tokens.dart';
import '../widgets/md3e_button_group.dart';
import '../widgets/md3e_slider.dart';

class SettingsScreen extends StatelessWidget {
  const SettingsScreen({super.key, required this.controller});
  final RecXController controller;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final cfg = controller.config;
    final src = controller.sources;
    final locked = controller.telemetry.isActive;

    final videoCard = _SettingsCard(
      icon: Icons.videocam_rounded,
      title: 'Видео и кодирование',
      children: [
                _SwitchRow(
                  title: 'Аппаратный GPU-энкодер',
                  subtitle: 'D3D11 VideoProcessor BGRA→NV12 без нагрузки на CPU',
                  value: cfg.hardwareEncoder,
                  enabled: !locked,
                  onChanged: (v) =>
                      controller.updateConfig(cfg.copyWith(hardwareEncoder: v)),
                ),
                const Divider(height: 20),
                _SwitchRow(
                  title: 'Эко-превью во время записи',
                  subtitle: 'Отключает превью при записи для экономии GPU',
                  value: cfg.ecoPreviewDuringRecord,
                  enabled: true,
                  onChanged: (v) => controller.updateConfig(
                      cfg.copyWith(ecoPreviewDuringRecord: v)),
                ),
                const Divider(height: 20),
                _SwitchRow(
                  title: 'Скрывать XyREC на записи и в превью',
                  subtitle: 'Окно программы исключается из захвата (WDA_EXCLUDEFROMCAPTURE)',
                  value: cfg.excludeFromCapture,
                  enabled: true,
                  onChanged: (v) => controller
                      .updateConfig(cfg.copyWith(excludeFromCapture: v)),
                ),
                const Divider(height: 20),
                _SwitchRow(
                  title: 'Сворачивать в трей при закрытии',
                  subtitle: 'При нажатии на крестик окно скрывается в системный трей',
                  value: cfg.closeToTray,
                  enabled: true,
                  onChanged: (v) =>
                      controller.updateConfig(cfg.copyWith(closeToTray: v)),
                ),
                const Divider(height: 20),
                _SwitchRow(
                  title: 'Сворачивать окно при старте',
                  subtitle: 'Скрывает окно после нажатия «Начать запись»',
                  value: cfg.minimizeOnRecord,
                  enabled: true,
                  onChanged: (v) => controller
                      .updateConfig(cfg.copyWith(minimizeOnRecord: v)),
                ),
                const Divider(height: 20),
                Row(
                  children: [
                    Text(
                      'Битрейт видео',
                      style: Md3eTypography.emphasizedTitleSmall(context),
                    ),
                    const Spacer(),
                    Text(
                      '${(cfg.bitrateKbps / 1000).toStringAsFixed(0)} Мбит/с',
                      style: Md3eTypography.emphasizedLabelLarge(context)
                          .copyWith(
                        color: cs.primary,
                        fontFeatures: Md3eTypography.tabular,
                      ),
                    ),
                  ],
                ),
                Md3eSlider(
                  value: (cfg.bitrateKbps / 1000).clamp(4.0, 60.0),
                  min: 4,
                  max: 60,
                  divisions: 28,
                  onChanged: locked
                      ? null
                      : (mbps) => controller.updateConfig(
                            cfg.copyWith(bitrateKbps: (mbps * 1000).round()),
                          ),
                ),
                const SizedBox(height: 8),
                Text(
                  'Разрешение вывода',
                  style: Theme.of(context)
                      .textTheme
                      .labelMedium
                      ?.copyWith(color: cs.onSurfaceVariant),
                ),
                const SizedBox(height: 8),
                Md3eConnectedButtonGroup<ResolutionPreset>(
                  enabled: !locked,
                  height: 38,
                  selected: cfg.resolution,
                  onSelected: (r) =>
                      controller.updateConfig(cfg.copyWith(resolution: r)),
                  options: const [
                    ConnectedGroupOption(
                        value: ResolutionPreset.native, label: 'Нативное'),
                    ConnectedGroupOption(
                        value: ResolutionPreset.p1440, label: '1440p'),
                    ConnectedGroupOption(
                        value: ResolutionPreset.p1080, label: '1080p'),
                    ConnectedGroupOption(
                        value: ResolutionPreset.p720, label: '720p'),
                  ],
                ),
                const Divider(height: 24),
                _GpuPickerRow(
                  adapters: src.gpuAdapters,
                  selectedIndex: cfg.gpuIndex,
                  enabled: !locked && cfg.hardwareEncoder,
                  onChanged: (idx) =>
                      controller.updateConfig(cfg.copyWith(gpuIndex: idx)),
                ),
                const SizedBox(height: 14),
                Text(
                  'Цветовой диапазон (BT.709)',
                  style: Theme.of(context)
                      .textTheme
                      .labelMedium
                      ?.copyWith(color: cs.onSurfaceVariant),
                ),
                const SizedBox(height: 8),
                Md3eConnectedButtonGroup<ColorRange>(
                  enabled: !locked,
                  height: 36,
                  selected: cfg.colorRange,
                  onSelected: (cr) =>
                      controller.updateConfig(cfg.copyWith(colorRange: cr)),
                  options: const [
                    ConnectedGroupOption(
                        value: ColorRange.limited, label: 'Стандарт (16–235)'),
                    ConnectedGroupOption(
                        value: ColorRange.full, label: 'Полный (0–255)'),
                  ],
                ),
                const SizedBox(height: 14),
                Text(
                  'Управление битрейтом (GPU / HW)',
                  style: Theme.of(context)
                      .textTheme
                      .labelMedium
                      ?.copyWith(color: cs.onSurfaceVariant),
                ),
                const SizedBox(height: 8),
                Md3eConnectedButtonGroup<RateControlMode>(
                  enabled: !locked,
                  height: 36,
                  selected: cfg.rateControl,
                  onSelected: (rc) =>
                      controller.updateConfig(cfg.copyWith(rateControl: rc)),
                  options: const [
                    ConnectedGroupOption(
                        value: RateControlMode.vbr, label: 'VBR'),
                    ConnectedGroupOption(
                        value: RateControlMode.cbr, label: 'CBR'),
                    ConnectedGroupOption(
                        value: RateControlMode.quality, label: 'CQP'),
                  ],
                ),
                const SizedBox(height: 14),
                Text(
                  'Пресет энкодера',
                  style: Theme.of(context)
                      .textTheme
                      .labelMedium
                      ?.copyWith(color: cs.onSurfaceVariant),
                ),
                const SizedBox(height: 8),
                Md3eConnectedButtonGroup<EncoderPreset>(
                  enabled: !locked,
                  height: 36,
                  selected: cfg.encoderPreset,
                  onSelected: (p) =>
                      controller.updateConfig(cfg.copyWith(encoderPreset: p)),
                  options: const [
                    ConnectedGroupOption(
                        value: EncoderPreset.speed, label: 'Скорость'),
                    ConnectedGroupOption(
                        value: EncoderPreset.balanced, label: 'Баланс'),
                    ConnectedGroupOption(
                        value: EncoderPreset.quality, label: 'Качество'),
                  ],
                ),
                const SizedBox(height: 14),
                Row(
                  children: [
                    Text(
                      'Целевое качество (CQP / VBR)',
                      style: Md3eTypography.emphasizedTitleSmall(context),
                    ),
                    const Spacer(),
                    Text(
                      '${cfg.quality}',
                      style: Md3eTypography.emphasizedLabelLarge(context)
                          .copyWith(
                        color: cs.primary,
                        fontFeatures: Md3eTypography.tabular,
                      ),
                    ),
                  ],
                ),
                Md3eSlider(
                  value: cfg.quality.clamp(50, 100).toDouble(),
                  min: 50,
                  max: 100,
                  divisions: 50,
                  onChanged: locked
                      ? null
                      : (q) => controller
                          .updateConfig(cfg.copyWith(quality: q.round())),
                ),
                const SizedBox(height: 10),
                Text(
                  'Качество живого превью (реалтайм)',
                  style: Theme.of(context)
                      .textTheme
                      .labelMedium
                      ?.copyWith(color: cs.onSurfaceVariant),
                ),
                const SizedBox(height: 8),
                Md3eConnectedButtonGroup<PreviewQuality>(
                  enabled: true,
                  height: 36,
                  selected: cfg.previewQuality,
                  onSelected: (pq) =>
                      controller.updateConfig(cfg.copyWith(previewQuality: pq)),
                  options: const [
                    ConnectedGroupOption(
                        value: PreviewQuality.compressed, label: 'Сжатое'),
                    ConnectedGroupOption(
                        value: PreviewQuality.sharp, label: 'Чёткое'),
                    ConnectedGroupOption(
                        value: PreviewQuality.exact, label: 'Как запись'),
                  ],
                ),
                const SizedBox(height: 14),
                Text(
                  'Таймер перед началом записи',
                  style: Theme.of(context)
                      .textTheme
                      .labelMedium
                      ?.copyWith(color: cs.onSurfaceVariant),
                ),
                const SizedBox(height: 8),
                Md3eConnectedButtonGroup<int>(
                  enabled: !locked,
                  height: 36,
                  selected: cfg.countdownSec,
                  onSelected: (sec) =>
                      controller.updateConfig(cfg.copyWith(countdownSec: sec)),
                  options: const [
                    ConnectedGroupOption(value: 0, label: 'Выкл'),
                    ConnectedGroupOption(value: 3, label: '3 сек'),
                    ConnectedGroupOption(value: 5, label: '5 сек'),
                  ],
                ),
                const SizedBox(height: 6),
                _SwitchRow(
                  title: 'Режим «Удачный кадр»',
                  subtitle:
                      'Пишет кольцо последних ${cfg.replayBufferSec} сек, старое удаляет, сохраняет по F8',
                  value: cfg.replayMode,
                  enabled: !locked && cfg.codec != VideoCodec.av1,
                  onChanged: (v) => controller.updateConfig(
                    cfg.copyWith(replayMode: v),
                  ),
                ),
                if (cfg.replayMode) ...[
                  const SizedBox(height: 6),
                  Md3eConnectedButtonGroup<int>(
                    enabled: !locked,
                    height: 36,
                    selected: cfg.replayBufferSec,
                    onSelected: (sec) => controller.updateConfig(
                      cfg.copyWith(replayBufferSec: sec),
                    ),
                    options: const [
                      ConnectedGroupOption(value: 30, label: '30 сек'),
                      ConnectedGroupOption(value: 70, label: '70 сек'),
                      ConnectedGroupOption(value: 120, label: '120 сек'),
                    ],
                  ),
                ],
                const SizedBox(height: 6),
                _SwitchRow(
                  title: 'Движок micro-fMP4 (тест)',
                  subtitle: cfg.codec == VideoCodec.av1
                      ? 'Для AV1 пока используется IMFSinkWriter'
                      : '4× NV12, меньше ОЗУ и CPU, сон GPU-энкодера на статике, краш-сейф',
                  value: cfg.experimentalMicroFmp4,
                  enabled: !locked && cfg.codec != VideoCodec.av1,
                  onChanged: (v) => controller.updateConfig(
                    cfg.copyWith(experimentalMicroFmp4: v),
                  ),
                ),
                const SizedBox(height: 6),
                Text(
                  'Интервал ключевых кадров (GOP)',
                  style: Theme.of(context)
                      .textTheme
                      .labelMedium
                      ?.copyWith(color: cs.onSurfaceVariant),
                ),
                const SizedBox(height: 8),
                Md3eConnectedButtonGroup<int>(
                  enabled: !locked,
                  height: 36,
                  selected: cfg.keyframeIntervalSec,
                  onSelected: (sec) => controller
                      .updateConfig(cfg.copyWith(keyframeIntervalSec: sec)),
                  options: const [
                    ConnectedGroupOption(value: 1, label: '1 сек'),
                    ConnectedGroupOption(value: 2, label: '2 сек'),
                    ConnectedGroupOption(value: 4, label: '4 сек'),
                  ],
                ),
      ],
    );

    final audioCard = _SettingsCard(
      icon: Icons.headphones_rounded,
      title: 'Аудиоустройства',
      children: [
                _DevicePickerRow(
                  label: 'Системный звук',
                  devices: src.outputDevices,
                  selectedId: cfg.systemAudioDeviceId,
                  enabled: !locked,
                  onChanged: (id) => controller
                      .updateConfig(cfg.copyWith(systemAudioDeviceId: id)),
                ),
                const SizedBox(height: 12),
                _DevicePickerRow(
                  label: 'Микрофон',
                  devices: src.inputDevices,
                  selectedId: cfg.micDeviceId,
                  enabled: !locked,
                  onChanged: (id) =>
                      controller.updateConfig(cfg.copyWith(micDeviceId: id)),
                ),
                const Divider(height: 24),
                _SwitchRow(
                  title: 'Шумоподавление микрофона',
                  subtitle: 'Фильтр гула 85 Гц и адаптивное подавление фона',
                  value: cfg.micNoiseSuppression,
                  enabled: true,
                  onChanged: (v) => controller
                      .updateConfig(cfg.copyWith(micNoiseSuppression: v)),
                ),
                const SizedBox(height: 16),
                Text(
                  'Битрейт AAC (48 кГц стерео)',
                  style: Theme.of(context)
                      .textTheme
                      .labelMedium
                      ?.copyWith(color: cs.onSurfaceVariant),
                ),
                const SizedBox(height: 8),
                Md3eConnectedButtonGroup<int>(
                  enabled: !locked,
                  height: 36,
                  selected: cfg.audioBitrateKbps,
                  onSelected: (b) => controller
                      .updateConfig(cfg.copyWith(audioBitrateKbps: b)),
                  options: const [
                    ConnectedGroupOption(value: 96, label: '96 кбит/с'),
                    ConnectedGroupOption(value: 128, label: '128 кбит/с'),
                    ConnectedGroupOption(value: 160, label: '160 кбит/с'),
                    ConnectedGroupOption(value: 192, label: '192 кбит/с'),
                  ],
                ),
      ],
    );

    final storageCard = _SettingsCard(
      icon: Icons.folder_rounded,
      title: 'Сохранение и клавиши',
      children: [
                Row(
                  children: [
                    Expanded(
                      child: Container(
                        padding: const EdgeInsets.symmetric(
                            horizontal: 14, vertical: 11),
                        decoration: BoxDecoration(
                          color: cs.surfaceContainerHigh,
                          borderRadius: BorderRadius.circular(Md3eRadius.large),
                        ),
                        child: Text(
                          cfg.outputDir.isEmpty
                              ? 'Папка по умолчанию'
                              : cfg.outputDir,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: Theme.of(context).textTheme.bodyMedium,
                        ),
                      ),
                    ),
                    const SizedBox(width: 10),
                    FilledButton.icon(
                      onPressed: controller.pickOutputFolder,
                      icon: const Icon(Icons.drive_file_move_rounded, size: 18),
                      label: const Text('Выбрать'),
                    ),
                  ],
                ),
                const SizedBox(height: 14),
                const Wrap(
                  spacing: 10,
                  runSpacing: 8,
                  children: [
                    _HotkeyBadge(keys: 'F8', label: 'Удачный кадр'),
                    _HotkeyBadge(keys: 'F9', label: 'Старт / Стоп'),
                    _HotkeyBadge(keys: 'F10', label: 'Пауза'),
                    _HotkeyBadge(keys: 'F11', label: 'Скриншот PNG'),
                  ],
                ),
      ],
    );

    final updateCard = _UpdateCard(controller: controller);

    return LayoutBuilder(
      builder: (context, constraints) {
        final twoCol = constraints.maxWidth >= 820;
        return SingleChildScrollView(
          padding: const EdgeInsets.fromLTRB(20, 16, 20, 28),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text(
                'Настройки',
                style: Md3eTypography.emphasizedHeadlineSmall(context),
              ),
              const SizedBox(height: 16),
              if (twoCol)
                Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Expanded(child: videoCard),
                    const SizedBox(width: 14),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.stretch,
                        children: [
                          audioCard,
                          const SizedBox(height: 14),
                          storageCard,
                          const SizedBox(height: 14),
                          updateCard,
                        ],
                      ),
                    ),
                  ],
                )
              else ...[
                videoCard,
                const SizedBox(height: 14),
                audioCard,
                const SizedBox(height: 14),
                storageCard,
                const SizedBox(height: 14),
                updateCard,
              ],
            ],
          ),
        );
      },
    );
  }
}

class _UpdateCard extends StatefulWidget {
  const _UpdateCard({required this.controller});
  final RecXController controller;

  @override
  State<_UpdateCard> createState() => _UpdateCardState();
}

class _UpdateCardState extends State<_UpdateCard> {
  bool _checking = false;
  bool _downloading = false;
  double _progress = 0;
  String? _status;
  UpdateInfo? _update;

  Future<void> _check() async {
    if (_checking || _downloading) return;
    setState(() {
      _checking = true;
      _status = null;
    });
    try {
      final info = await UpdateService.checkLatest();
      if (!mounted) return;
      setState(() {
        _update = info;
        _status = info == null
            ? 'Установлена последняя версия ($kAppVersion)'
            : 'Доступна версия ${info.tagName}';
      });
    } catch (_) {
      if (!mounted) return;
      setState(() => _status = 'Не удалось проверить обновления');
    } finally {
      if (mounted) setState(() => _checking = false);
    }
  }

  Future<void> _install() async {
    final info = _update;
    if (info == null || _downloading) return;
    final url = info.setupDownloadUrl;
    if (url == null || url.isEmpty) {
      widget.controller.openFile(info.htmlUrl);
      return;
    }
    setState(() {
      _downloading = true;
      _progress = 0;
      _status = 'Загрузка ${info.tagName}...';
    });
    File? downloaded;
    try {
      downloaded = await UpdateService.downloadInstaller(
        url,
        onProgress: (p) {
          if (mounted) setState(() => _progress = p);
        },
      );
      if (!mounted) return;
      await UpdateService.runInstaller(downloaded);
      if (!mounted) return;
      widget.controller.forceQuit();
    } catch (_) {
      if (downloaded != null) {
        try {
          if (await downloaded.exists()) await downloaded.delete();
        } catch (_) {}
      }
      if (!mounted) return;
      setState(() {
        _downloading = false;
        _status = 'Ошибка загрузки обновления';
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final update = _update;
    return _SettingsCard(
      icon: Icons.system_update_rounded,
      title: 'Обновления',
      children: [
        Row(
          children: [
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    'XyREC $kAppVersion',
                    style: Md3eTypography.emphasizedTitleSmall(context),
                  ),
                  if (_status != null) ...[
                    const SizedBox(height: 4),
                    Text(
                      _status!,
                      style: Theme.of(context).textTheme.bodySmall?.copyWith(
                            color: update != null
                                ? cs.primary
                                : cs.onSurfaceVariant,
                          ),
                    ),
                  ],
                ],
              ),
            ),
            const SizedBox(width: 12),
            if (update == null)
              FilledButton.tonalIcon(
                onPressed: _checking ? null : _check,
                icon: const Icon(Icons.refresh_rounded, size: 18),
                label: Text(_checking ? 'Проверка...' : 'Проверить'),
              )
            else
              FilledButton.icon(
                onPressed: _downloading ? null : _install,
                icon: const Icon(Icons.download_rounded, size: 18),
                label: Text(_downloading
                    ? '${(_progress * 100).round()}%'
                    : 'Установить'),
              ),
          ],
        ),
        if (_downloading) ...[
          const SizedBox(height: 12),
          ClipRRect(
            borderRadius: BorderRadius.circular(Md3eRadius.full),
            child: LinearProgressIndicator(value: _progress > 0 ? _progress : null),
          ),
        ],
        if (update != null && update.releaseNotes.isNotEmpty) ...[
          const SizedBox(height: 12),
          Text(
            update.releaseNotes,
            maxLines: 6,
            overflow: TextOverflow.ellipsis,
            style: Theme.of(context).textTheme.bodySmall?.copyWith(
                  color: cs.onSurfaceVariant,
                ),
          ),
        ],
      ],
    );
  }
}

class _SettingsCard extends StatelessWidget {
  const _SettingsCard({
    required this.icon,
    required this.title,
    required this.children,
  });

  final IconData icon;
  final String title;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    return Container(
      padding: const EdgeInsets.all(16),
      decoration: BoxDecoration(
        color: cs.surfaceContainerLow,
        borderRadius: BorderRadius.circular(Md3eRadius.large),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Icon(icon, size: 18, color: cs.onSurfaceVariant),
              const SizedBox(width: 8),
              Text(
                title,
                style: Md3eTypography.emphasizedTitleMedium(context),
              ),
            ],
          ),
          const SizedBox(height: 16),
          ...children,
        ],
      ),
    );
  }
}

class _SwitchRow extends StatelessWidget {
  const _SwitchRow({
    required this.title,
    required this.subtitle,
    required this.value,
    required this.enabled,
    required this.onChanged,
  });

  final String title;
  final String subtitle;
  final bool value;
  final bool enabled;
  final ValueChanged<bool> onChanged;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    return Row(
      children: [
        Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                title,
                style: Md3eTypography.emphasizedTitleSmall(context),
              ),
              const SizedBox(height: 2),
              Text(
                subtitle,
                style: Theme.of(context)
                    .textTheme
                    .bodySmall
                    ?.copyWith(color: cs.onSurfaceVariant),
              ),
            ],
          ),
        ),
        const SizedBox(width: 12),
        Switch(
          value: value,
          onChanged: enabled ? onChanged : null,
        ),
      ],
    );
  }
}

class _GpuPickerRow extends StatelessWidget {
  const _GpuPickerRow({
    required this.adapters,
    required this.selectedIndex,
    required this.enabled,
    required this.onChanged,
  });

  final List<GpuAdapterInfo> adapters;
  final int selectedIndex;
  final bool enabled;
  final ValueChanged<int> onChanged;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final effectiveVal =
        adapters.any((a) => a.index == selectedIndex) ? selectedIndex : -1;

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(
          'GPU-адаптер',
          style: Theme.of(context)
              .textTheme
              .labelMedium
              ?.copyWith(color: cs.onSurfaceVariant),
        ),
        const SizedBox(height: 6),
        Opacity(
          opacity: enabled ? 1.0 : 0.45,
          child: Container(
            height: 44,
            padding: const EdgeInsets.symmetric(horizontal: 12),
            decoration: BoxDecoration(
              color: cs.surfaceContainerHigh,
              borderRadius: BorderRadius.circular(Md3eRadius.large),
            ),
            child: DropdownButtonHideUnderline(
              child: DropdownButton<int>(
                value: effectiveVal,
                isExpanded: true,
                dropdownColor: cs.surfaceContainerHighest,
                borderRadius: BorderRadius.circular(Md3eRadius.large),
                items: [
                  const DropdownMenuItem(
                    value: -1,
                    child: Text('Авто (основной адаптер)'),
                  ),
                  for (final a in adapters)
                    DropdownMenuItem(
                      value: a.index,
                      child: Text(
                        a.vramMb > 0 ? '${a.name} (${a.vramMb} МБ)' : a.name,
                        overflow: TextOverflow.ellipsis,
                      ),
                    ),
                ],
                onChanged: enabled ? (v) => onChanged(v ?? -1) : null,
              ),
            ),
          ),
        ),
      ],
    );
  }
}

class _DevicePickerRow extends StatelessWidget {
  const _DevicePickerRow({
    required this.label,
    required this.devices,
    required this.selectedId,
    required this.enabled,
    required this.onChanged,
  });

  final String label;
  final List<AudioDeviceInfo> devices;
  final String selectedId;
  final bool enabled;
  final ValueChanged<String> onChanged;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final effectiveVal =
        devices.any((d) => d.id == selectedId) ? selectedId : '';

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(
          label,
          style: Theme.of(context)
              .textTheme
              .labelMedium
              ?.copyWith(color: cs.onSurfaceVariant),
        ),
        const SizedBox(height: 6),
        Opacity(
          opacity: enabled ? 1.0 : 0.45,
          child: Container(
            height: 44,
            padding: const EdgeInsets.symmetric(horizontal: 12),
            decoration: BoxDecoration(
              color: cs.surfaceContainerHigh,
              borderRadius: BorderRadius.circular(Md3eRadius.large),
            ),
            child: DropdownButtonHideUnderline(
              child: DropdownButton<String>(
                value: effectiveVal,
                isExpanded: true,
                dropdownColor: cs.surfaceContainerHighest,
                borderRadius: BorderRadius.circular(Md3eRadius.large),
                items: [
                  const DropdownMenuItem(
                    value: '',
                    child: Text('Системное устройство по умолчанию'),
                  ),
                  for (final d in devices)
                    DropdownMenuItem(
                      value: d.id,
                      child: Text(
                        d.isDefault ? '${d.name} (По умолчанию)' : d.name,
                        overflow: TextOverflow.ellipsis,
                      ),
                    ),
                ],
                onChanged: enabled ? (v) => onChanged(v ?? '') : null,
              ),
            ),
          ),
        ),
      ],
    );
  }
}

class _HotkeyBadge extends StatelessWidget {
  const _HotkeyBadge({required this.keys, required this.label});
  final String keys;
  final String label;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
      decoration: BoxDecoration(
        color: cs.surfaceContainerHigh,
        borderRadius: BorderRadius.circular(Md3eRadius.large),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
            decoration: BoxDecoration(
              color: cs.primary,
              borderRadius: BorderRadius.circular(Md3eRadius.small),
            ),
            child: Text(
              keys,
              style: Md3eTypography.emphasizedLabelSmall(context)
                  .copyWith(color: cs.onPrimary),
            ),
          ),
          const SizedBox(width: 8),
          Text(label, style: Theme.of(context).textTheme.labelMedium),
        ],
      ),
    );
  }
}
