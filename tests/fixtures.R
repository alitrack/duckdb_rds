saveRDS(lm(mpg~wt, mtcars), 'lm.rds')
saveRDS(data.frame(i=c(7L,NA_integer_,0L), x=c(NA_real_,NaN,1.25), ok=c(TRUE,FALSE,NA), txt=c('甲',NA,''), grp=factor(c('乙','甲',NA))), 'frame.rds')
saveRDS(data.frame(i=rep(3L,5000)), 'long.rds',compress=FALSE)
saveRDS(data.frame(x=numeric()), 'empty.rds')
