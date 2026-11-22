FROM alpine:3.21.3
RUN apk add --no-cache dnsmasq nginx iproute2 ipcalc
COPY entrypoint.sh /entrypoint.sh
RUN chmod +x /entrypoint.sh
ENTRYPOINT ["/entrypoint.sh"]
