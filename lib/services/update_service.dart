import 'dart:convert';
import 'dart:io';

const String kAppVersion = '0.1.6';
const String kGithubRepo = 'Fsfq/XyREC';

class UpdateInfo {
  const UpdateInfo({
    required this.version,
    required this.tagName,
    required this.releaseNotes,
    required this.htmlUrl,
    this.setupDownloadUrl,
  });

  final String version;
  final String tagName;
  final String releaseNotes;
  final String htmlUrl;
  final String? setupDownloadUrl;
}

class UpdateService {
  static final HttpClient _client = HttpClient()
    ..connectionTimeout = const Duration(seconds: 8);

  static Future<UpdateInfo?> checkLatest() async {
    final uri = Uri.parse('https://api.github.com/repos/$kGithubRepo/releases/latest');
    final req = await _client.getUrl(uri);
    req.headers.set(HttpHeaders.userAgentHeader, 'XyREC/$kAppVersion');
    req.headers.set(HttpHeaders.acceptHeader, 'application/vnd.github+json');
    final resp = await req.close().timeout(const Duration(seconds: 10));
    if (resp.statusCode != 200) {
      await resp.drain<void>();
      return null;
    }
    final body = await resp.transform(utf8.decoder).join();
    final json = jsonDecode(body) as Map<String, dynamic>;
    final tag = (json['tag_name'] as String? ?? '').trim();
    if (tag.isEmpty) return null;

    final remoteVer = _normalizeVersion(tag);
    if (!_isNewer(remoteVer, kAppVersion)) {
      return null;
    }

    String? setupUrl;
    final assets = json['assets'];
    if (assets is List) {
      for (final a in assets) {
        if (a is Map<String, dynamic>) {
          final name = (a['name'] as String? ?? '').toLowerCase();
          if (name.endsWith('.exe') && name.contains('setup')) {
            setupUrl = a['browser_download_url'] as String?;
            break;
          }
        }
      }
    }

    return UpdateInfo(
      version: remoteVer,
      tagName: tag,
      releaseNotes: (json['body'] as String? ?? '').trim(),
      htmlUrl: json['html_url'] as String? ??
          'https://github.com/$kGithubRepo/releases/latest',
      setupDownloadUrl: setupUrl,
    );
  }

  static Future<File> downloadInstaller(
    String url, {
    void Function(double progress)? onProgress,
  }) async {
    final req = await _client.getUrl(Uri.parse(url));
    req.headers.set(HttpHeaders.userAgentHeader, 'XyREC/$kAppVersion');
    final resp = await req.close().timeout(const Duration(seconds: 30));
    if (resp.statusCode != 200) {
      await resp.drain<void>();
      throw HttpException('HTTP ${resp.statusCode}');
    }

    final total = resp.contentLength;
    final outFile = File('${Directory.systemTemp.path}\\XyREC_Setup_update.exe');
    final sink = outFile.openWrite();
    int received = 0;
    try {
      await for (final chunk in resp) {
        sink.add(chunk);
        received += chunk.length;
        if (total > 0 && onProgress != null) {
          onProgress((received / total).clamp(0.0, 1.0));
        }
      }
      await sink.flush();
    } finally {
      await sink.close();
    }
    return outFile;
  }

  static Future<void> runInstaller(File installer) async {
    await Process.start(
      installer.path,
      const ['--update'],
      mode: ProcessStartMode.detached,
    );
  }

  static String _normalizeVersion(String raw) {
    final trimmed = raw.trim().replaceFirst(RegExp(r'^[vV]'), '');
    return trimmed.split(RegExp(r'[^0-9.]')).firstWhere(
          (s) => s.isNotEmpty,
          orElse: () => '0.0.0',
        );
  }

  static bool _isNewer(String remote, String local) {
    final rParts = remote.split('.').map((e) => int.tryParse(e) ?? 0).toList();
    final lParts = local.split('.').map((e) => int.tryParse(e) ?? 0).toList();
    final maxLen = rParts.length > lParts.length ? rParts.length : lParts.length;
    for (int i = 0; i < maxLen; i++) {
      final r = i < rParts.length ? rParts[i] : 0;
      final l = i < lParts.length ? lParts[i] : 0;
      if (r != l) return r > l;
    }
    return false;
  }
}
