import 'dart:io';
import 'dart:convert';

import 'package:openvine/providers/thirty_days_quest_providers.dart';
import 'package:openvine/test_ports.dart';
import 'package:openvine/features/feature_flags/models/feature_flag.dart';
import 'package:openvine/features/feature_flags/services/build_configuration.dart';
import 'package:riverpod/riverpod.dart';
import 'package:quest_repository/quest_repository.dart';

void check(bool cond, String message) {
  if (!cond) throw StateError(message);
}

Future<void> main(List<String> args) async {
  final on = args.single == 'on';
  check(
    const BuildConfiguration().getDefault(FeatureFlag.thirtyDaysOfDivine) == on,
    'build flag',
  );
  for (final scenario in [
    'active',
    'not_eligible',
    'unknown',
    'holdout',
    'public',
  ]) {
    gets = posts = signs = writes = clients = tz = 0;
    pending.clear();
    progress = jsonDecode(File('progress_active.json').readAsStringSync());
    progress['today'] = 1;
    for (final d in progress['days']) {
      d.addAll({
        'state': d['day'] == 1 ? 'open' : 'locked',
        'onTime': false,
        'completedAt': null,
      });
      if (d.containsKey('current')) d['current'] = 0;
    }
    if (scenario != 'public') {
      // Move an app-confirmed action to day one ONLY in this synthetic fixture.
      final days = progress['days'];
      final other = days.singleWhere((d) => d['questId'] == 'send_message');
      for (final field in ['questId', 'confirmation']) {
        final tmp = days.first[field];
        days.first[field] = other[field];
        other[field] = tmp;
      }
      progress['status'] = scenario;
    }
    // Keep a matching open day even on excluded statuses to catch status-gate failures.
    final container = ProviderContainer();
    final report = container.read(reportQuestActionProvider);
    final repo = container.read(questRepositoryProvider);
    check(
      (repo != null) == on &&
          (container.read(questApiClientProvider) != null) == on,
      'provider gate',
    );
    report(QuestAppAction.messageSent);
    report(QuestAppAction.messageSent);
    await Future.wait(pending);
    final credits = repo?.currentProgress?.completedCount ?? 0;
    final expected = on && scenario == 'active' ? 1 : 0;
    check(posts == expected && credits == expected, 'credit count $scenario');
    check(
      gets == (on ? 1 : 0) &&
          clients == (on ? 1 : 0) &&
          tz == gets &&
          signs == gets + posts &&
          writes == signs,
      'effects $scenario',
    );
    check(pending.length == (on ? 2 : 0), 'detached tasks');
    if (on && scenario == 'unknown')
      check(
        repo!.currentProgress!.status == QuestStatus.notEligible,
        'unknown status',
      );
    if (on && scenario == 'public') {
      final day = repo!.currentProgress!.days.first;
      check(
        day.questId == 'profile_basics' &&
            day.confirmation == QuestConfirmation.public &&
            day.state == QuestDayState.open,
        'public schedule',
      );
    }
    print(
      'flag=${args.single} fixture=$scenario calls=2 clients=$clients auth=$signs GET=$gets POST=$posts cacheWrites=$writes credits=$credits',
    );
    container.dispose();
  }
}
