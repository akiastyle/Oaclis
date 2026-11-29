<?php
// delivery.php v1.0.2
declare(strict_types=1);

function pushSubscription(mixed $value): array {
    $endpoint=$value['endpoint']??null;
    $keys=$value['keys']??null;
    if (!is_string($endpoint) || strlen($endpoint)>2048 ||
        !preg_match('~^https://fcm\.googleapis\.com/(?:fcm/send|wp)/[A-Za-z0-9_:.%-]+$~D',$endpoint) ||
        !is_array($keys) || !is_string($keys['auth']??null) || !is_string($keys['p256dh']??null) ||
        !preg_match('/^[A-Za-z0-9_-]{22}$/D',$keys['auth']) ||
        !preg_match('/^B[A-Za-z0-9_-]{86}$/D',$keys['p256dh'])) {
        throw new RuntimeException('Invalid push subscription');
    }
    return ['endpoint'=>$endpoint,'keys'=>['auth'=>$keys['auth'],'p256dh'=>$keys['p256dh']]];
}

function claimPushAlerts(array &$state): array {
    $out=[];
    foreach ($state['devices'] as &$phone) {
        if (($phone['status']??null)!=='approved'||!isset($phone['push'])) continue;
        $names=array_column($phone['chats']??[],'name','id');
        $phone['push_sent']=array_intersect_key($phone['push_sent']??[],$names);
        foreach ($state['jobs']??[] as $job) {
            $chat=$job['chat_id'];
            if (!isset($names[$chat])||$job['id']!=='oaclis-turn-alert'||!in_array($job['text']??null,['push','push-endpoint'],true)||(float)$job['progress']!==100.0||
                (int)floor(microtime(true)*1000)-$job['updated_at']>90000||
                ($phone['push_sent'][$chat]??0)>=$job['updated_at']) continue;
            $phone['push_sent'][$chat]=$job['updated_at'];
            $out[]=[$phone['push'],['chat'=>$chat,'name'=>$names[$chat],'at'=>$job['updated_at']]];
        }
    }
    unset($phone);
    return $out;
}

function deliverPushAlerts(array $alerts,array $vapid): void {
    try {
        require __DIR__.'/vendor/autoload.php';
        $push=new \Minishlink\WebPush\WebPush(['VAPID'=>['subject'=>'https://oaclis.krprojects.it']+$vapid],['TTL'=>60,'urgency'=>'normal'],3,['allow_redirects'=>false,'connect_timeout'=>2]);
        foreach ($alerts as [$subscription,$payload]) {
            try {
                $push->queueNotification(\Minishlink\WebPush\Subscription::create(pushSubscription($subscription)),json_encode($payload,JSON_THROW_ON_ERROR|JSON_UNESCAPED_UNICODE));
            } catch (Throwable) {error_log('Oaclis push: notifica non accodata');}
        }
        foreach ($push->flush() as $report) {
            if (!$report->isSuccess()) error_log('Oaclis push: invio non riuscito');
        }
    } catch (Throwable) {error_log('Oaclis push: servizio non disponibile');}
}
