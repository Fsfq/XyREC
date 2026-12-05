import 'package:flutter_test/flutter_test.dart';
import 'package:recx/ffi/recx_controller.dart';
import 'package:recx/theme/md3e_tokens.dart';

void main() {
  test('MD3E optical nested corner radius calculation', () {
    expect(Md3eRadius.nested(28, 12), 16);
    expect(Md3eRadius.nested(48, 14), 34);
    expect(Md3eRadius.nested(8, 16), 0);
  });

  test('Duration and byte formatters', () {
    expect(formatDurationMs(0), '00:00');
    expect(formatDurationMs(65000), '01:05');
    expect(formatDurationMs(3661000), '01:01:01');
    expect(formatBytes(1024 * 1024 * 12), '12.0 МБ');
  });
}
