import 'package:flutter/material.dart';

class XyrecWordmark extends StatelessWidget {
  const XyrecWordmark({
    super.key,
    required this.style,
  });

  final TextStyle? style;

  static const Color redAccent = Color(0xFFFF2D2D);

  @override
  Widget build(BuildContext context) {
    final base = style ?? DefaultTextStyle.of(context).style;
    final fg = base.color ?? Theme.of(context).colorScheme.onSurface;
    return Text.rich(
      TextSpan(
        style: base,
        children: [
          TextSpan(text: 'Xy', style: TextStyle(color: fg)),
          const TextSpan(text: 'R', style: TextStyle(color: redAccent)),
          TextSpan(text: 'EC', style: TextStyle(color: fg)),
        ],
      ),
      maxLines: 1,
      overflow: TextOverflow.fade,
      softWrap: false,
    );
  }
}
