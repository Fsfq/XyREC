import 'package:flutter/material.dart';
import '../ffi/recx_controller.dart';
import '../theme/md3e_tokens.dart';
import '../widgets/md3e_button_group.dart';
import '../widgets/spring_motion.dart';

enum _LibraryFilter { all, video, audio, image }

class LibraryScreen extends StatefulWidget {
  const LibraryScreen({super.key, required this.controller});
  final RecXController controller;

  @override
  State<LibraryScreen> createState() => _LibraryScreenState();
}

class _LibraryScreenState extends State<LibraryScreen> {
  _LibraryFilter _filter = _LibraryFilter.all;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final all = widget.controller.recordings;
    final filtered = all.where((e) {
      return switch (_filter) {
        _LibraryFilter.all => true,
        _LibraryFilter.video => e.isVideo,
        _LibraryFilter.audio => e.isAudio,
        _LibraryFilter.image => e.isImage,
      };
    }).toList();

    return Padding(
      padding: const EdgeInsets.fromLTRB(24, 16, 24, 24),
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
                      style: Md3eTypography.emphasizedHeadlineSmall(context),
                    ),
                    const SizedBox(height: 4),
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
              const SizedBox(width: 16),
              FilledButton.tonalIcon(
                onPressed: widget.controller.openOutputFolder,
                icon: const Icon(Icons.folder_open_rounded, size: 18),
                label: const Text('Папка'),
              ),
              const SizedBox(width: 8),
              IconButton.filledTonal(
                onPressed: widget.controller.refreshRecordings,
                tooltip: 'Обновить',
                icon: const Icon(Icons.refresh_rounded, size: 20),
              ),
            ],
          ),
          const SizedBox(height: 16),
          Align(
            alignment: Alignment.centerLeft,
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 460),
              child: Md3eConnectedButtonGroup<_LibraryFilter>(
                height: 38,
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
          ),
          const SizedBox(height: 16),
          Expanded(
            child: filtered.isEmpty
                ? _EmptyLibrary(isAll: _filter == _LibraryFilter.all)
                : ListView.separated(
                    itemCount: filtered.length,
                    separatorBuilder: (_, _) => const SizedBox(height: 8),
                    itemBuilder: (ctx, i) => _RecordingTile(
                      entry: filtered[i],
                      onPlay: () => widget.controller.openFile(filtered[i].path),
                      onReveal: () =>
                          widget.controller.revealInExplorer(filtered[i].path),
                      onDelete: () => _confirmDelete(ctx, filtered[i]),
                    ),
                  ),
          ),
        ],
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
      widget.controller.deleteRecording(entry);
    }
  }
}

class _RecordingTile extends StatelessWidget {
  const _RecordingTile({
    required this.entry,
    required this.onPlay,
    required this.onReveal,
    required this.onDelete,
  });

  final RecordingEntry entry;
  final VoidCallback onPlay;
  final VoidCallback onReveal;
  final VoidCallback onDelete;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    final iconData = entry.isVideo
        ? Icons.movie_rounded
        : entry.isAudio
            ? Icons.graphic_eq_rounded
            : Icons.image_rounded;

    final metaParts = <String>[
      entry.extension.toUpperCase(),
      formatBytes(entry.sizeBytes),
      if (entry.durationMs > 0) formatDurationMs(entry.durationMs),
      if (entry.width > 0 && entry.height > 0) '${entry.width}×${entry.height}',
    ];

    return ExpressivePressable(
      onTap: onPlay,
      pressedScale: 0.99,
      hoverScale: 1.004,
      builder: (ctx, hovered, pressed) {
        return SpringColor(
          color: hovered ? cs.surfaceContainerHigh : cs.surfaceContainerLow,
          role: SpringRole.fastEffects,
          builder: (ctx, bg, _) {
            return Container(
              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
              decoration: BoxDecoration(
                color: bg,
                borderRadius: BorderRadius.circular(Md3eRadius.medium),
                border: Border.all(color: cs.outlineVariant),
              ),
              child: Row(
                children: [
                  Container(
                    width: 40,
                    height: 40,
                    decoration: BoxDecoration(
                      color: cs.surfaceContainerHighest,
                      borderRadius: BorderRadius.circular(Md3eRadius.small),
                    ),
                    child: Icon(iconData, color: cs.onSurface, size: 20),
                  ),
                  const SizedBox(width: 14),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          entry.filename,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: Md3eTypography.emphasizedTitleSmall(ctx),
                        ),
                        const SizedBox(height: 3),
                        Text(
                          metaParts.join('   '),
                          style: Theme.of(ctx).textTheme.bodySmall?.copyWith(
                                color: cs.onSurfaceVariant,
                                fontFeatures: Md3eTypography.tabular,
                              ),
                        ),
                      ],
                    ),
                  ),
                  IconButton.filledTonal(
                    onPressed: onPlay,
                    tooltip: 'Открыть',
                    icon: const Icon(Icons.play_arrow_rounded, size: 20),
                  ),
                  const SizedBox(width: 6),
                  IconButton(
                    onPressed: onReveal,
                    tooltip: 'Показать в Проводнике',
                    icon: const Icon(Icons.folder_open_rounded, size: 20),
                  ),
                  const SizedBox(width: 2),
                  IconButton(
                    onPressed: onDelete,
                    tooltip: 'Удалить файл',
                    icon: Icon(Icons.delete_outline_rounded,
                        size: 20, color: cs.error),
                  ),
                ],
              ),
            );
          },
        );
      },
    );
  }
}

class _EmptyLibrary extends StatelessWidget {
  const _EmptyLibrary({required this.isAll});
  final bool isAll;

  @override
  Widget build(BuildContext context) {
    final cs = Theme.of(context).colorScheme;
    return Center(
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 32, vertical: 28),
        decoration: BoxDecoration(
          color: cs.surfaceContainerLow,
          borderRadius: BorderRadius.circular(Md3eRadius.extraLarge),
        ),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(Icons.video_library_outlined,
                size: 44, color: cs.onSurfaceVariant),
            const SizedBox(height: 12),
            Text(
              isAll ? 'Пока нет записей' : 'Нет файлов в этой категории',
              style: Md3eTypography.emphasizedTitleMedium(context),
            ),
            const SizedBox(height: 4),
            Text(
              'Нажмите «Начать запись» или F9 — файлы появятся здесь мгновенно',
              style: Theme.of(context)
                  .textTheme
                  .bodySmall
                  ?.copyWith(color: cs.onSurfaceVariant),
            ),
          ],
        ),
      ),
    );
  }
}
