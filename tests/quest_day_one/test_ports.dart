// Test doubles for the mobile provider's platform dependencies. All HTTP stays in memory.
import 'dart:convert';

import 'package:riverpod/riverpod.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:openvine/features/feature_flags/models/feature_flag.dart';
import 'package:openvine/features/feature_flags/services/build_configuration.dart';

final key = 'ab' * 32; // Synthetic account.
final isFeatureEnabledProvider = Provider.family<bool, FeatureFlag>(
  (_, flag) => const BuildConfiguration().getDefault(flag),
);
final nostrSessionProvider = Provider((_) => (signedInPubkey: key as String?));
final currentAuthRpcCapabilityProvider = Provider((_) => true);
final authServiceProvider = Provider(
  (_) => (currentPublicKeyHex: key, canPublishNostrWritesNow: true),
);

class FlutterTimezone {
  static Future<dynamic> getLocalTimezone() async {
    tz++;
    return (identifier: 'UTC');
  }
}

final nip98AuthServiceProvider = Provider((_) => FakeSigner());

class HttpMethod {
  static String? parse(String v) => v;
}

class FakeSigner {
  Future<dynamic> createAuthToken({
    required url,
    required method,
    required payload,
    required allowUserInteraction,
  }) async {
    signs++;
    return (authorizationHeader: 'Nostr fixture', signedEvent: (pubkey: key));
  }
}

int gets = 0, posts = 0, signs = 0, writes = 0, clients = 0, tz = 0;
var pending = <Future<void>>[];
late Map<String, dynamic> progress;
final instrumentedHttpClientFactoryProvider = Provider(
  (_) => () {
    clients++;
    return MockClient((req) async {
      if (req.method == 'GET' && req.url.path.endsWith('/progress')) {
        gets++;
      } else if (req.method == 'POST' && req.url.path.endsWith('/reports')) {
        posts++;
        final body = jsonDecode(req.body);
        if (body.length != 2 ||
            body['questId'] != 'send_message' ||
            body['day'] != 1)
          throw StateError('unexpected app payload');
        progress['days'][0].addAll({
          'state': 'done',
          'completedAt': '2026-11-20T13:05:00Z',
          'onTime': true,
        });
      } else {
        throw StateError('unexpected mock request');
      }
      return http.Response(jsonEncode(progress), 200);
    });
  },
);
http.Client Nip98HttpClient({
  required http.Client inner,
  required authService,
  required trustedOrigin,
  required allowUserInteraction,
}) => inner;

class CacheSync {
  static Stream<({T data, bool isLive})> watchOne<T>({
    required key,
    required ttl,
    required fetch,
    required T Function(String) fromJson,
    required toJson,
  }) => throw StateError('unexpected watch');
  static Future<void> write<T>({
    required String key,
    required T value,
    required String Function(T) toJson,
    required Duration ttl,
  }) async {
    writes++;
  }

  static Future<void> invalidate(String key) =>
      throw StateError('unexpected invalidation');
}

enum LogCategory { system }

void runDetached(
  Future<void> value,
  String message, {
  required logName,
  required category,
}) {
  pending.add(value);
}
